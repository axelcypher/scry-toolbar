//! Behaviour of the search engine with scripted providers.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use indexmap::IndexMap;
use parking_lot::Mutex;
use scry_config::{AccessMode, ConfirmPolicy, ProviderSettings};
use scry_core::*;
use tokio::sync::mpsc::UnboundedReceiver;

/// A provider whose behaviour is set per test.
struct Mock {
    info: ProviderInfo,
    items: Vec<Item>,
    delay: Duration,
    error: Option<ProviderError>,
    calls: AtomicUsize,
    queries: Mutex<Vec<Query>>,
    executed: Mutex<Vec<(String, String, serde_json::Value)>>,
}

impl Mock {
    fn new(id: &str, titles: &[&str]) -> Self {
        let items = titles
            .iter()
            .map(|t| Item::new(*t, *t).action(Action::open(format!("https://{t}.example"))))
            .collect();
        Self {
            info: ProviderInfo::local(id, id.to_uppercase()),
            items,
            delay: Duration::ZERO,
            error: None,
            calls: AtomicUsize::new(0),
            queries: Mutex::new(Vec::new()),
            executed: Mutex::new(Vec::new()),
        }
    }

    fn info(mut self, f: impl FnOnce(ProviderInfo) -> ProviderInfo) -> Self {
        self.info = f(self.info);
        self
    }

    fn items(mut self, items: Vec<Item>) -> Self {
        self.items = items;
        self
    }

    fn delay(mut self, d: Duration) -> Self {
        self.delay = d;
        self
    }

    fn error(mut self, e: ProviderError) -> Self {
        self.error = Some(e);
        self
    }
}

#[async_trait]
impl Provider for Mock {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.queries.lock().push(query.clone());
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        match &self.error {
            Some(e) => Err(e.clone()),
            None => Ok(self.items.clone()),
        }
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        self.executed
            .lock()
            .push((item_id.to_owned(), command.to_owned(), args.clone()));
        Ok(ActionOutcome::message(format!("{command} {item_id}")).refreshed())
    }
}

struct Setup {
    engine: Engine,
    platform: Arc<RecordingPlatform>,
    history: Arc<History>,
}

fn setup(
    providers: Vec<Arc<dyn Provider>>,
    config: EngineConfig,
    overrides: IndexMap<String, ProviderSettings>,
) -> Setup {
    let platform = Arc::new(RecordingPlatform::default());
    let history = Arc::new(History::in_memory(Duration::from_secs(14 * 86_400)).unwrap());
    let engine = Engine::new(platform.clone(), Some(history.clone()), config);
    engine.set_providers(providers, &overrides);
    Setup {
        engine,
        platform,
        history,
    }
}

fn config() -> EngineConfig {
    EngineConfig {
        remote_debounce: Duration::ZERO,
        ..EngineConfig::default()
    }
}

async fn last(mut rx: UnboundedReceiver<SearchUpdate>) -> (SearchUpdate, usize) {
    let mut count = 0;
    let mut last = None;
    while let Some(u) = rx.recv().await {
        count += 1;
        let done = u.done;
        last = Some(u);
        if done {
            break;
        }
    }
    (last.expect("at least one update"), count)
}

fn ids(u: &SearchUpdate) -> Vec<&str> {
    u.items.iter().map(|r| r.item.id.as_str()).collect()
}

#[tokio::test]
async fn merges_providers_ranks_and_streams() {
    let a = Arc::new(Mock::new("a", &["docker-01", "web"]));
    let b = Arc::new(Mock::new("b", &["docker-02"]).delay(Duration::from_millis(50)));
    let s = setup(vec![a, b], config(), IndexMap::new());
    let (u, count) = last(s.engine.search("docker")).await;
    assert_eq!(count, 2, "one update per finished provider");
    assert!(u.done);
    assert_eq!(ids(&u), ["a:docker-01", "b:docker-02"]);
    assert!(
        u.providers
            .iter()
            .all(|p| matches!(p.state, ProviderState::Done { .. }))
    );
    assert!(u.scope.is_empty());
}

#[tokio::test]
async fn keywords_scope_the_search() {
    let px = Arc::new(Mock::new("proxmox.cluster", &["web", "db"]).info(|i| i.keyword("px")));
    let other = Arc::new(Mock::new("other", &["web"]));
    let s = setup(vec![px.clone(), other.clone()], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("px web")).await;
    assert_eq!(ids(&u), ["proxmox.cluster:web"]);
    assert_eq!(u.scope, ["PROXMOX.CLUSTER"]);
    assert_eq!(u.query.text, "web");
    assert_eq!(other.calls.load(Ordering::SeqCst), 0);

    // A bare keyword lists everything of the provider.
    let (u, _) = last(s.engine.search("px ")).await;
    assert_eq!(u.items.len(), 2);

    // Without the space it is a normal search.
    let (u, _) = last(s.engine.search("px")).await;
    assert!(u.scope.is_empty());
}

#[tokio::test]
async fn slow_and_failing_providers_do_not_block_others() {
    let fast = Arc::new(Mock::new("fast", &["result"]));
    let slow = Arc::new(Mock::new("slow", &["result"]).delay(Duration::from_secs(5)));
    let broken = Arc::new(Mock::new("broken", &[]).error(ProviderError::new(
        ProviderErrorKind::Unauthorized,
        "token rejected",
    )));
    let cfg = EngineConfig {
        timeout: Duration::from_millis(200),
        ..config()
    };
    let s = setup(vec![fast, slow, broken], cfg, IndexMap::new());
    let started = std::time::Instant::now();
    let (u, _) = last(s.engine.search("result")).await;
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(ids(&u), ["fast:result"]);
    let state = |id: &str| {
        u.providers
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .state
            .clone()
    };
    assert_eq!(state("slow"), ProviderState::TimedOut);
    assert!(
        matches!(state("broken"), ProviderState::Failed { error, .. } if error.kind == ProviderErrorKind::Unauthorized)
    );
}

#[tokio::test]
async fn a_new_search_cancels_the_previous_one() {
    let slow = Arc::new(Mock::new("slow", &["x"]).delay(Duration::from_millis(300)));
    let s = setup(vec![slow], config(), IndexMap::new());
    let mut first = s.engine.search("x");
    let second = s.engine.search("x");
    let (u, _) = last(second).await;
    assert_eq!(u.generation, 2);
    // The first receiver ends without a final update.
    let mut first_done = false;
    while let Some(u) = first.recv().await {
        first_done |= u.done;
    }
    assert!(!first_done);
}

#[tokio::test]
async fn remote_providers_are_debounced() {
    let remote = Arc::new(Mock::new("remote", &["x"]).info(|i| ProviderInfo { remote: true, ..i }));
    let cfg = EngineConfig {
        remote_debounce: Duration::from_millis(150),
        ..EngineConfig::default()
    };
    let s = setup(vec![remote.clone()], cfg, IndexMap::new());
    let _ = s.engine.search("x");
    let _ = s.engine.search("xy");
    let (u, _) = last(s.engine.search("x")).await;
    assert_eq!(u.items.len(), 1);
    assert_eq!(
        remote.calls.load(Ordering::SeqCst),
        1,
        "only the last keystroke reaches the remote system"
    );
}

fn vm_item() -> Item {
    Item::new("vm/100", "web")
        .action(Action::open("https://pve.example/#v1:0:=qemu%2F100"))
        .action(Action::invoke(
            "vm.start",
            "Start",
            Risk::Change,
            serde_json::json!({"vmid": 100}),
        ))
        .action(Action::invoke(
            "vm.stop",
            "Stop",
            Risk::Dangerous,
            serde_json::json!({"vmid": 100}),
        ))
}

#[tokio::test]
async fn read_only_hides_and_refuses_changes() {
    let px = Arc::new(
        Mock::new("px", &[])
            .items(vec![vm_item()])
            .info(|i| i.mode(AccessMode::ReadOnly)),
    );
    let s = setup(vec![px.clone()], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("web")).await;
    let actions: Vec<_> = u.items[0]
        .item
        .actions
        .iter()
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(actions, ["open"]);
    let e = s
        .engine
        .execute("px:vm/100", "vm.stop", true, "web")
        .await
        .unwrap_err();
    assert_eq!(e, ExecError::UnknownAction("vm.stop".into()));
    assert!(px.executed.lock().is_empty());
}

#[tokio::test]
async fn confirmation_policy_and_invoke() {
    let px = Arc::new(Mock::new("px", &[]).items(vec![vm_item()]));
    let s = setup(vec![px.clone()], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("web")).await;
    assert!(!u.items[0].confirm_default);

    // Dangerous needs confirmation, Change does not under the default policy.
    let e = s
        .engine
        .execute("px:vm/100", "vm.stop", false, "web")
        .await
        .unwrap_err();
    assert!(
        matches!(e, ExecError::ConfirmationRequired { risk: Risk::Dangerous, ref prompt } if prompt.contains("Stop"))
    );
    assert!(px.executed.lock().is_empty());
    let out = s
        .engine
        .execute("px:vm/100", "vm.start", false, "web")
        .await
        .unwrap();
    assert_eq!(out.message.as_deref(), Some("vm.start vm/100"));
    assert!(out.refresh);
    s.engine
        .execute("px:vm/100", "vm.stop", true, "web")
        .await
        .unwrap();
    let executed = px.executed.lock().clone();
    assert_eq!(executed.len(), 2);
    assert_eq!(
        executed[1],
        (
            "vm/100".to_owned(),
            "vm.stop".to_owned(),
            serde_json::json!({"vmid": 100})
        )
    );

    let audit = s.history.audit_entries(10).unwrap();
    assert_eq!(audit.len(), 2);
    assert_eq!(audit[0].action_id, "vm.stop");
    assert_eq!(audit[0].outcome, AuditOutcome::Ok);

    // Under "changes" a start asks too.
    s.engine.set_config(EngineConfig {
        confirm: ConfirmPolicy::Changes,
        ..config()
    });
    let e = s
        .engine
        .execute("px:vm/100", "vm.start", false, "web")
        .await
        .unwrap_err();
    assert!(matches!(
        e,
        ExecError::ConfirmationRequired {
            risk: Risk::Change,
            ..
        }
    ));
}

#[tokio::test]
async fn platform_actions_and_errors() {
    let p = Arc::new(
        Mock::new("p", &[]).items(vec![Item::new("u", "url").action(Action::copy(
            "copy-url",
            "Copy URL",
            "https://x.example",
        ))]),
    );
    let s = setup(vec![p], config(), IndexMap::new());
    let _ = last(s.engine.search("url")).await;
    let out = s
        .engine
        .execute("p:u", "copy-url", false, "url")
        .await
        .unwrap();
    assert!(out.close);
    assert_eq!(
        *s.platform.calls.lock(),
        vec![PlatformCall::Copy("https://x.example".into())]
    );
    *s.platform.fail_with.lock() = Some("clipboard busy".into());
    assert_eq!(
        s.engine
            .execute("p:u", "copy-url", false, "url")
            .await
            .unwrap_err(),
        ExecError::Platform("clipboard busy".into())
    );
    assert_eq!(
        s.engine
            .execute("p:nope", "x", false, "")
            .await
            .unwrap_err(),
        ExecError::UnknownItem
    );
}

#[tokio::test]
async fn chosen_results_rank_higher_next_time() {
    let p = Arc::new(Mock::new("p", &["note-alpha", "note-beta"]));
    let s = setup(vec![p], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("note")).await;
    assert_eq!(ids(&u)[0], "p:note-alpha");
    s.engine
        .execute("p:note-beta", "open", false, "note")
        .await
        .unwrap();
    let (u, _) = last(s.engine.search("note")).await;
    assert_eq!(ids(&u)[0], "p:note-beta");
    assert_eq!(
        *s.platform.calls.lock(),
        vec![PlatformCall::Open("https://note-beta.example".into())]
    );
}

#[tokio::test]
async fn fallback_runs_when_nothing_matches() {
    let normal = Arc::new(Mock::new("files", &["report"]));
    let web = Arc::new(
        Mock::new("web", &[])
            .items(vec![
                Item::new("g", "Search the web")
                    .relevance(0.5)
                    .action(Action::open("https://search.example")),
            ])
            .info(|i| i.keyword("g").global(false)),
    );
    let s = setup(vec![normal, web.clone()], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("zzz unknown")).await;
    assert!(u.fallback);
    assert_eq!(ids(&u), ["web:g"]);
    assert_eq!(web.queries.lock()[0].text, "zzz unknown");
    let (u, _) = last(s.engine.search("report")).await;
    assert!(!u.fallback);
    assert_eq!(web.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn empty_query_shows_recent_results() {
    let p = Arc::new(Mock::new("p", &["alpha", "beta"]));
    let s = setup(vec![p.clone()], config(), IndexMap::new());
    let _ = last(s.engine.search("alpha")).await;
    s.engine
        .execute("p:alpha", "open", false, "alpha")
        .await
        .unwrap();
    let (u, count) = last(s.engine.search("")).await;
    assert_eq!(count, 1);
    assert_eq!(ids(&u), ["p:alpha"]);
    assert_eq!(
        p.calls.load(Ordering::SeqCst),
        1,
        "providers are not asked for an empty query"
    );
    // Recent results stay executable.
    s.engine
        .execute("p:alpha", "open", false, "")
        .await
        .unwrap();
    s.engine.forget("p:alpha");
    let (u, _) = last(s.engine.search(" ")).await;
    assert!(u.items.is_empty());
}

#[tokio::test]
async fn overrides_disable_rekey_and_weigh() {
    let a = Arc::new(Mock::new("a", &["same"]));
    let b = Arc::new(Mock::new("b", &["same"]));
    let off = Arc::new(Mock::new("off", &["same"]));
    let mut o = IndexMap::new();
    o.insert(
        "b".to_owned(),
        ProviderSettings {
            weight: Some(2.0),
            keyword: Some("bb".into()),
            ..ProviderSettings::default()
        },
    );
    o.insert(
        "off".to_owned(),
        ProviderSettings {
            enabled: Some(false),
            ..ProviderSettings::default()
        },
    );
    let s = setup(vec![a, b, off.clone()], config(), o);
    let (u, _) = last(s.engine.search("same")).await;
    assert_eq!(ids(&u), ["b:same", "a:same"]);
    assert_eq!(off.calls.load(Ordering::SeqCst), 0);
    let (u, _) = last(s.engine.search("BB same")).await;
    assert_eq!(ids(&u), ["b:same"]);
    let summary = s.engine.providers();
    assert_eq!(
        summary.iter().find(|p| p.info.id == "b").unwrap().weight,
        2.0
    );
}

#[tokio::test]
async fn duplicates_and_items_without_actions_are_dropped() {
    let p = Arc::new(Mock::new("p", &[]).items(vec![
        Item::new("1", "dup").action(Action::open("a")),
        Item::new("1", "dup").action(Action::open("b")),
        Item::new("2", "dup no action"),
    ]));
    let bad = Arc::new(Mock::new("bad:id", &["dup"]));
    let s = setup(vec![p, bad], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("dup")).await;
    assert_eq!(ids(&u), ["p:1"]);
    assert_eq!(s.engine.providers().len(), 1, "ids with ':' are rejected");
}

#[tokio::test]
async fn max_results_are_respected() {
    let titles: Vec<String> = (0..50).map(|i| format!("item {i}")).collect();
    let refs: Vec<&str> = titles.iter().map(String::as_str).collect();
    let p = Arc::new(Mock::new("p", &refs));
    let mut o = IndexMap::new();
    o.insert(
        "p".to_owned(),
        ProviderSettings {
            max_results: Some(5),
            ..ProviderSettings::default()
        },
    );
    let s = setup(vec![p], config(), o);
    let (u, _) = last(s.engine.search("item")).await;
    assert_eq!(u.items.len(), 5);
}
