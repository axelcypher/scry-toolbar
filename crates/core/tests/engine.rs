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
        .execute("px:vm/100", "vm.stop", None, "web")
        .await
        .unwrap_err();
    assert_eq!(e, ExecError::UnknownAction("vm.stop".into()));
    assert!(px.executed.lock().is_empty());
}

#[tokio::test]
async fn results_on_screen_obey_a_new_read_only_mode() {
    let full = Arc::new(Mock::new("px", &[]).items(vec![vm_item()]));
    let s = setup(vec![full.clone()], config(), IndexMap::new());
    let _ = last(s.engine.search("web")).await;
    // The configuration changes to read-only while the result is still shown.
    let ro = Arc::new(
        Mock::new("px", &[])
            .items(vec![vm_item()])
            .info(|i| i.mode(AccessMode::ReadOnly)),
    );
    s.engine.set_providers(vec![ro.clone()], &IndexMap::new());
    let e = s
        .engine
        .execute("px:vm/100", "vm.start", None, "web")
        .await
        .unwrap_err();
    assert_eq!(
        e,
        ExecError::ReadOnly {
            provider: "PX".into()
        }
    );
    assert!(full.executed.lock().is_empty() && ro.executed.lock().is_empty());
    let audit = s.history.audit_entries(10).unwrap();
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].outcome, AuditOutcome::Refused);
    // Safe actions still work.
    s.engine
        .execute("px:vm/100", "open", None, "web")
        .await
        .unwrap();
    // A provider that is gone runs nothing at all.
    s.engine.set_providers(Vec::new(), &IndexMap::new());
    assert_eq!(
        s.engine
            .execute("px:vm/100", "open", None, "web")
            .await
            .unwrap_err(),
        ExecError::UnknownItem
    );
}

/// First call: confirmation required, returns the token. Second call with the token runs it.
async fn confirm_and_run(s: &Setup, item: &str, action: &str) -> Result<ActionOutcome, ExecError> {
    match s.engine.execute(item, action, None, "web").await {
        Err(ExecError::ConfirmationRequired { token, .. }) => {
            s.engine.execute(item, action, Some(&token), "web").await
        }
        other => other,
    }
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
        .execute("px:vm/100", "vm.stop", None, "web")
        .await
        .unwrap_err();
    assert!(
        matches!(e, ExecError::ConfirmationRequired { risk: Risk::Dangerous, ref prompt, .. } if prompt.contains("Stop"))
    );
    assert!(px.executed.lock().is_empty());
    let out = s
        .engine
        .execute("px:vm/100", "vm.start", None, "web")
        .await
        .unwrap();
    assert_eq!(out.message.as_deref(), Some("vm.start vm/100"));
    assert!(out.refresh);
    confirm_and_run(&s, "px:vm/100", "vm.stop").await.unwrap();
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
    assert_eq!(
        audit[0].outcome,
        AuditOutcome::Ok,
        "the started entry is completed"
    );

    // Under "changes" a start asks too.
    s.engine.set_config(EngineConfig {
        confirm: ConfirmPolicy::Changes,
        ..config()
    });
    let e = s
        .engine
        .execute("px:vm/100", "vm.start", None, "web")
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
async fn confirmation_tokens_are_bound_and_single_use() {
    let px = Arc::new(Mock::new("px", &[]).items(vec![vm_item()]));
    let s = setup(
        vec![px.clone()],
        EngineConfig {
            confirm: ConfirmPolicy::Changes,
            ..config()
        },
        IndexMap::new(),
    );
    let _ = last(s.engine.search("web")).await;
    let Err(ExecError::ConfirmationRequired { token, .. }) =
        s.engine.execute("px:vm/100", "vm.start", None, "web").await
    else {
        panic!("confirmation expected");
    };
    // A token for "start" does not confirm "stop", and is consumed by the attempt.
    let e = s
        .engine
        .execute("px:vm/100", "vm.stop", Some(&token), "web")
        .await
        .unwrap_err();
    assert!(matches!(e, ExecError::ConfirmationRequired { .. }));
    let e = s
        .engine
        .execute("px:vm/100", "vm.start", Some(&token), "web")
        .await
        .unwrap_err();
    assert!(
        matches!(e, ExecError::ConfirmationRequired { .. }),
        "single use"
    );
    // An invented token does nothing.
    let e = s
        .engine
        .execute("px:vm/100", "vm.start", Some("0000"), "web")
        .await
        .unwrap_err();
    assert!(matches!(e, ExecError::ConfirmationRequired { .. }));
    assert!(px.executed.lock().is_empty());
    confirm_and_run(&s, "px:vm/100", "vm.start").await.unwrap();
    assert_eq!(px.executed.lock().len(), 1);
}

#[tokio::test]
async fn remote_providers_may_only_open_web_addresses() {
    let items = vec![
        Item::new("web", "web link").action(Action::open("https://ok.example")),
        Item::new("cmd", "cmd link").action(Action::open(r"C:\Windows\System32\cmd.exe")),
        Item::new("file", "file link").action(Action::open("file:///C:/x")),
        Item::new("unc", "unc link").action(Action::open(r"\\server\share")),
        Item::new("launch", "launch link").action(Action::new(
            "run",
            "Run",
            Risk::Safe,
            ActionKind::Launch {
                program: "calc.exe".into(),
                args: vec![],
                cwd: None,
                elevated: false,
            },
        )),
        Item::new("mixed", "mixed link")
            .action(Action::open("calc.exe"))
            .action(Action::copy("copy", "Copy", "x")),
    ];
    let remote = Arc::new(
        Mock::new("remote", &[])
            .items(items.clone())
            .info(|i| ProviderInfo { remote: true, ..i }),
    );
    let local = Arc::new(Mock::new("local", &[]).items(items));
    let s = setup(vec![remote, local], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("link")).await;
    let remote_ids: Vec<_> = u
        .items
        .iter()
        .filter(|r| r.provider == "remote")
        .map(|r| r.item.id.as_str())
        .collect();
    assert_eq!(remote_ids.len(), 2, "{remote_ids:?}");
    assert!(remote_ids.contains(&"remote:web") && remote_ids.contains(&"remote:mixed"));
    let mixed = u
        .items
        .iter()
        .find(|r| r.item.id == "remote:mixed")
        .unwrap();
    assert_eq!(
        mixed.item.actions.len(),
        1,
        "the program action is dropped, copy stays"
    );
    assert_eq!(
        u.items.iter().filter(|r| r.provider == "local").count(),
        6,
        "local providers are not limited"
    );
    assert!(s.platform.calls.lock().is_empty());
}

#[tokio::test]
async fn panicking_provider_is_reported_as_failed() {
    struct Panics;
    #[async_trait]
    impl Provider for Panics {
        fn info(&self) -> ProviderInfo {
            ProviderInfo::local("boom", "Boom")
        }
        async fn search(&self, _: &Query) -> Result<Vec<Item>, ProviderError> {
            panic!("provider bug");
        }
    }
    let ok = Arc::new(Mock::new("ok", &["x"]));
    let s = setup(vec![Arc::new(Panics), ok], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("x")).await;
    assert!(u.done);
    let boom = u.providers.iter().find(|p| p.id == "boom").unwrap();
    assert!(
        matches!(&boom.state, ProviderState::Failed { error, .. } if error.code.as_deref() == Some("crashed")),
        "{boom:?}"
    );
    assert_eq!(ids(&u), ["ok:x"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_newest_of_concurrent_searches_always_completes() {
    let p = Arc::new(Mock::new("p", &["x"]).delay(Duration::from_millis(2)));
    let s = setup(vec![p], config(), IndexMap::new());
    for round in 1..=200u64 {
        let a = s.engine.clone();
        let b = s.engine.clone();
        let (ra, rb) = tokio::join!(
            tokio::spawn(async move { a.search("x") }),
            tokio::spawn(async move { b.search("x") })
        );
        let mut finals = Vec::new();
        for rx in [ra.unwrap(), rb.unwrap()] {
            let mut rx = rx;
            while let Some(u) = rx.recv().await {
                if u.done {
                    finals.push(u.generation);
                }
            }
        }
        // Two generations per round: exactly the later one completes.
        assert_eq!(finals, vec![round * 2], "round {round}");
    }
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
        .execute("p:u", "copy-url", None, "url")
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
            .execute("p:u", "copy-url", None, "url")
            .await
            .unwrap_err(),
        ExecError::Platform(PlatformError::failed("clipboard busy"))
    );
    assert_eq!(
        s.engine.execute("p:nope", "x", None, "").await.unwrap_err(),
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
        .execute("p:note-beta", "open", None, "note")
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
        .execute("p:alpha", "open", None, "alpha")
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
    s.engine.execute("p:alpha", "open", None, "").await.unwrap();
    s.engine.forget("p:alpha");
    let (u, _) = last(s.engine.search(" ")).await;
    assert!(u.items.is_empty());
}

#[tokio::test]
async fn recent_results_can_be_switched_off() {
    let p = Arc::new(Mock::new("p", &["alpha"]));
    let s = setup(
        vec![p.clone()],
        EngineConfig {
            recent: false,
            ..config()
        },
        IndexMap::new(),
    );
    let _ = last(s.engine.search("alpha")).await;
    s.engine
        .execute("p:alpha", "open", None, "alpha")
        .await
        .unwrap();
    let (u, _) = last(s.engine.search("")).await;
    assert!(u.items.is_empty(), "{:?}", ids(&u));
    // The use still counts for the ranking, and the list comes back when switched on again.
    s.engine.set_config(config());
    let (u, _) = last(s.engine.search("")).await;
    assert_eq!(ids(&u), ["p:alpha"]);
}

/// A provider whose Enter depends on a setting that changes after a result was used.
struct Fresh {
    inner: Mock,
    /// What Enter does now: `None` keeps the copy, `Some(risk)` an "invoke" of that risk.
    enter: Mutex<Option<Risk>>,
}

#[async_trait]
impl Provider for Fresh {
    fn info(&self) -> ProviderInfo {
        self.inner.info.clone()
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        self.inner.search(query).await
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        self.inner.execute(item_id, command, args).await
    }

    fn refresh(&self, item_id: &str, mut item: Item) -> Item {
        if let Some(risk) = *self.enter.lock() {
            item.actions.insert(
                0,
                Action::invoke(
                    "watch",
                    format!("Watch {item_id}"),
                    risk,
                    serde_json::Value::Null,
                ),
            );
        }
        item
    }
}

#[tokio::test]
async fn recent_results_are_refreshed_by_their_provider() {
    let p = Arc::new(Fresh {
        inner: Mock::new("p", &["alpha"]),
        enter: Mutex::new(None),
    });
    let s = setup(vec![p.clone()], config(), IndexMap::new());
    let _ = last(s.engine.search("alpha")).await;
    s.engine
        .execute("p:alpha", "open", None, "alpha")
        .await
        .unwrap();
    // The setting changed since: the recent list shows the result as the provider offers it now,
    // and Enter runs that (the copy in the history had "open" first).
    *p.enter.lock() = Some(Risk::Safe);
    let (u, _) = last(s.engine.search("")).await;
    let actions: Vec<_> = u.items[0]
        .item
        .actions
        .iter()
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(actions, ["watch", "open"]);
    assert_eq!(u.items[0].item.actions[0].title, "Watch alpha");
    s.engine
        .execute("p:alpha", "watch", None, "")
        .await
        .unwrap();
    assert_eq!(
        p.inner
            .executed
            .lock()
            .last()
            .map(|(i, c, _)| (i.as_str(), c.as_str())),
        Some(("alpha", "watch"))
    );
    // A refreshed result whose Enter is no longer safe is not offered as recent at all.
    *p.enter.lock() = Some(Risk::Change);
    let (u, _) = last(s.engine.search("")).await;
    assert!(u.items.is_empty(), "{:?}", ids(&u));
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
async fn configuration_forces_read_only() {
    let px = Arc::new(Mock::new("px", &[]).items(vec![vm_item()]));
    let mut o = IndexMap::new();
    o.insert(
        "px".to_owned(),
        ProviderSettings {
            mode: Some(AccessMode::ReadOnly),
            ..ProviderSettings::default()
        },
    );
    let s = setup(vec![px.clone()], config(), o);
    let (u, _) = last(s.engine.search("web")).await;
    assert_eq!(
        u.items[0].item.actions.len(),
        1,
        "only the safe open action is offered"
    );
    // A read-only provider cannot be switched to full by configuration.
    let ro = Arc::new(
        Mock::new("ro", &[])
            .items(vec![vm_item()])
            .info(|i| i.mode(AccessMode::ReadOnly)),
    );
    let mut o = IndexMap::new();
    o.insert(
        "ro".to_owned(),
        ProviderSettings {
            mode: Some(AccessMode::Full),
            ..ProviderSettings::default()
        },
    );
    s.engine.set_providers(vec![ro], &o);
    let (u, _) = last(s.engine.search("web")).await;
    assert_eq!(u.items[0].item.actions.len(), 1);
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

/// Every error variant serialises (the user interface receives them as JSON).
#[test]
fn exec_errors_serialise_flat() {
    let all = [
        ExecError::UnknownItem,
        ExecError::UnknownAction("x".into()),
        ExecError::ConfirmationRequired {
            risk: Risk::Dangerous,
            prompt: "Stop?".into(),
            token: "t".into(),
        },
        ExecError::ReadOnly {
            provider: "PX".into(),
        },
        ExecError::Provider(ProviderError::failed("boom").with_code("crashed")),
        ExecError::Platform(PlatformError::new(PlatformErrorKind::NotFound).with_target("C:/x")),
        ExecError::NotAllowed("no".into()),
        ExecError::AuditUnavailable("disk full".into()),
    ];
    for e in all {
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["error"], e.code());
        assert_eq!(v["message"], e.to_string());
    }
    let v = serde_json::to_value(ExecError::ConfirmationRequired {
        risk: Risk::Change,
        prompt: "p".into(),
        token: "t".into(),
    })
    .unwrap();
    assert_eq!(
        (v["risk"].as_str(), v["token"].as_str()),
        (Some("change"), Some("t"))
    );
}

#[tokio::test]
async fn confirmation_tokens_expire() {
    let px = Arc::new(Mock::new("px", &[]).items(vec![vm_item()]));
    let cfg = EngineConfig {
        confirmation_ttl: Duration::from_millis(50),
        ..config()
    };
    let s = setup(vec![px.clone()], cfg, IndexMap::new());
    let _ = last(s.engine.search("web")).await;
    let Err(ExecError::ConfirmationRequired { token, .. }) =
        s.engine.execute("px:vm/100", "vm.stop", None, "web").await
    else {
        panic!("confirmation expected");
    };
    tokio::time::sleep(Duration::from_millis(120)).await;
    let e = s
        .engine
        .execute("px:vm/100", "vm.stop", Some(&token), "web")
        .await
        .unwrap_err();
    assert!(
        matches!(e, ExecError::ConfirmationRequired { .. }),
        "an expired token confirms nothing"
    );
    assert!(px.executed.lock().is_empty());
}

#[tokio::test]
async fn maintain_prunes_old_audit_entries() {
    let s = setup(Vec::new(), config(), IndexMap::new());
    let old = AuditEntry {
        at: 0,
        provider: "p".into(),
        item_id: "p:x".into(),
        item_title: "x".into(),
        action_id: "a".into(),
        action_title: "A".into(),
        risk: Risk::Change,
        outcome: AuditOutcome::Ok,
        message: None,
    };
    s.history.audit(&old).unwrap();
    s.engine.maintain();
    assert!(s.history.audit_entries(10).unwrap().is_empty());
}

#[tokio::test]
async fn audit_without_history_refuses_changes() {
    let px = Arc::new(Mock::new("px", &[]).items(vec![vm_item()]));
    let platform = Arc::new(RecordingPlatform::default());
    let engine = Engine::new(platform, None, config());
    engine.set_providers(vec![px.clone()], &IndexMap::new());
    let _ = last(engine.search("web")).await;
    let e = engine
        .execute("px:vm/100", "vm.start", None, "web")
        .await
        .unwrap_err();
    assert!(matches!(e, ExecError::AuditUnavailable(_)), "{e:?}");
    assert!(px.executed.lock().is_empty());
    // Safe actions do not need the audit log.
    engine
        .execute("px:vm/100", "open", None, "web")
        .await
        .unwrap();
}

#[tokio::test]
async fn unaudited_providers_leave_no_audit_entries() {
    let own = Arc::new(
        Mock::new("scry", &[])
            .items(vec![vm_item()])
            .info(|i| i.unaudited()),
    );
    let s = setup(vec![own.clone()], config(), IndexMap::new());
    let _ = last(s.engine.search("web")).await;
    s.engine
        .execute("scry:vm/100", "vm.start", None, "web")
        .await
        .unwrap();
    assert_eq!(own.executed.lock().len(), 1);
    assert!(s.history.audit_entries(10).unwrap().is_empty());

    // Without a history database they still run: nothing needs to be recorded.
    let platform = Arc::new(RecordingPlatform::default());
    let engine = Engine::new(platform, None, config());
    engine.set_providers(vec![own.clone()], &IndexMap::new());
    let _ = last(engine.search("web")).await;
    engine
        .execute("scry:vm/100", "vm.start", None, "web")
        .await
        .unwrap();
    assert_eq!(own.executed.lock().len(), 2);
}

#[tokio::test]
async fn copy_reports_a_translatable_code() {
    let p = Arc::new(Mock::new("p", &[]).items(vec![
        Item::new("x", "x").action(Action::copy("copy", "Copy", "text")),
    ]));
    let s = setup(vec![p], config(), IndexMap::new());
    let _ = last(s.engine.search("x")).await;
    let out = s.engine.execute("p:x", "copy", None, "x").await.unwrap();
    assert_eq!(out.code.as_deref(), Some("copied"));
}

#[tokio::test]
async fn transient_results_are_not_remembered() {
    let windows = Arc::new(Mock::new("windows", &["editor"]).info(|i| i.transient()));
    let apps = Arc::new(Mock::new("apps", &["editor-app"]));
    let s = setup(vec![windows, apps], config(), IndexMap::new());
    let _ = last(s.engine.search("editor")).await;
    s.engine
        .execute("windows:editor", "open", None, "editor")
        .await
        .unwrap();
    s.engine
        .execute("apps:editor-app", "open", None, "editor")
        .await
        .unwrap();
    let (recent, _) = last(s.engine.search("")).await;
    assert_eq!(ids(&recent), ["apps:editor-app"]);
}

#[tokio::test]
async fn remote_results_cannot_point_at_local_files() {
    let item = Item::new("x", "share")
        .icon(Icon::File(
            r"\\attacker.example.internal\share\x.exe".into(),
        ))
        .preview(Preview::Image(
            r"\\attacker.example.internal\share\x.png".into(),
        ))
        .action(
            Action::open("https://x.example.internal").with_icon(Icon::File(r"C:\x.exe".into())),
        );
    let remote = Arc::new(
        Mock::new("ha", &[])
            .items(vec![item.clone()])
            .info(|i| ProviderInfo { remote: true, ..i }),
    );
    let local = Arc::new(Mock::new("files", &[]).items(vec![item]));
    let s = setup(vec![remote, local], config(), IndexMap::new());
    let (u, _) = last(s.engine.search("share")).await;
    let remote = u.items.iter().find(|r| r.provider == "ha").unwrap();
    assert_eq!(remote.item.icon, None);
    assert_eq!(remote.item.preview, None);
    assert_eq!(remote.item.actions[0].icon, None);
    let local = u.items.iter().find(|r| r.provider == "files").unwrap();
    assert!(
        matches!(local.item.icon, Some(Icon::File(_))),
        "local providers keep file icons"
    );
}

/// A search started on a thread without a Tokio runtime (a synchronous command on the main
/// thread of the window toolkit) runs on the runtime given with `set_runtime`.
#[test]
fn a_search_outside_the_runtime_runs_on_the_engines_own() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let s = setup(
        vec![Arc::new(Mock::new("a", &["docker-01"]))],
        config(),
        IndexMap::new(),
    );
    s.engine.set_runtime(rt.handle().clone());
    let engine = s.engine.clone();
    let rx = std::thread::spawn(move || engine.search("docker"))
        .join()
        .unwrap();
    let (update, _) = rt.block_on(last(rx));
    assert_eq!(ids(&update), ["a:docker-01"]);
}
