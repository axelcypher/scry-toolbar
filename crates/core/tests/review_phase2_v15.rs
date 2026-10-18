// Reviewer-Tests (P2v15), übernommen aus review-tests/phase-2-attempt-15.rs (Bericht: docs/reviews/phase-2-attempt-15.md); Gegenproben.
//
// Reviewer-Tests Phase 2 (Launcher shell), Versuch 15 (Nachtrag, Zuletzt verwendet/Panel).
//
// Geprüfter Stand: c7d3332 (Zweig recent-and-panel). Gehört nach
// crates/core/tests/review_phase2_v15.rs. Alle Tests sind Gegenproben und bestehen mit diesem
// Stand; sie prüfen die Behebung von P2v14-M1 und P2v14-N1 über die übernommenen Tests hinaus
// (Enter nach der Bereinigung, Nur-Lesen, Ausführen und Verlauf, der Provider nach einer Panik).
// Befund-Tests (`befund_`) gibt es in dieser Runde nicht: Die neuen Befunde in
// docs/reviews/phase-2-attempt-15.md betreffen Doku und Tests, nicht das Verhalten.
//
// Gegenstand ist `Provider::refresh` im Pfad der Liste „Zuletzt verwendet“ (`recent_items`,
// `sanitize`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use indexmap::IndexMap;
use parking_lot::Mutex;
use scry_core::*;
use tokio::sync::mpsc::UnboundedReceiver;

// --- Hilfen -------------------------------------------------------------------------------------

type Refresh = Box<dyn Fn(&str, Item) -> Item + Send + Sync>;

/// Ein Provider mit einem Ergebnis `alpha` und einem frei setzbaren `refresh`.
struct P {
    info: ProviderInfo,
    refresh: Mutex<Option<Refresh>>,
    seen: Mutex<Vec<String>>,
    executed: Mutex<Vec<(String, String)>>,
}

impl P {
    fn new(info: ProviderInfo) -> Self {
        Self {
            info,
            refresh: Mutex::new(None),
            seen: Mutex::new(Vec::new()),
            executed: Mutex::new(Vec::new()),
        }
    }

    fn on_refresh(&self, f: impl Fn(&str, Item) -> Item + Send + Sync + 'static) {
        *self.refresh.lock() = Some(Box::new(f));
    }

    fn plain(&self) {
        *self.refresh.lock() = None;
    }
}

#[async_trait]
impl Provider for P {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(vec![
            Item::new("alpha", "alpha").action(Action::open("https://alpha.example")),
        ])
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        _args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        self.executed
            .lock()
            .push((item_id.to_owned(), command.to_owned()));
        Ok(ActionOutcome::closed())
    }

    fn refresh(&self, item_id: &str, item: Item) -> Item {
        self.seen.lock().push(item_id.to_owned());
        match &*self.refresh.lock() {
            Some(f) => f(item_id, item),
            None => item,
        }
    }
}

fn engine(providers: Vec<Arc<dyn Provider>>) -> (Engine, Arc<History>) {
    let platform = Arc::new(RecordingPlatform::default());
    let history = Arc::new(History::in_memory(Duration::from_secs(14 * 86_400)).unwrap());
    let e = Engine::new(
        platform,
        Some(history.clone()),
        EngineConfig {
            remote_debounce: Duration::ZERO,
            ..EngineConfig::default()
        },
    );
    e.set_providers(providers, &IndexMap::new());
    (e, history)
}

async fn last(mut rx: UnboundedReceiver<SearchUpdate>) -> Option<SearchUpdate> {
    let mut last = None;
    while let Ok(Some(u)) = tokio::time::timeout(Duration::from_secs(5), rx.recv()).await {
        let done = u.done;
        last = Some(u);
        if done {
            break;
        }
    }
    last
}

/// Sucht `alpha` und führt es aus: danach steht es im Verlauf.
async fn used(e: &Engine, id: &str) {
    let _ = last(e.search("alpha")).await;
    e.execute(id, "open", None, "alpha").await.unwrap();
}

fn ids(item: &Item) -> Vec<&str> {
    item.actions.iter().map(|a| a.id.as_str()).collect()
}

fn launch() -> Action {
    Action::new(
        "run",
        "Run",
        Risk::Safe,
        ActionKind::Launch {
            program: r"C:\Windows\System32\notepad.exe".into(),
            args: Vec::new(),
            cwd: None,
            elevated: false,
        },
    )
}

// --- Gegenproben (bestehen) ---------------------------------------------------------------------

/// Entferntes System: `refresh` stellt eine nicht erlaubte Aktion vor die erlaubte, setzt ein
/// lokales Symbol am Ergebnis und an der Aktion und eine andere Kennung. Wie in der Suche fällt
/// die nicht erlaubte weg, die nächste wird Enter, die Symbole verschwinden, die Kennung bleibt.
/// Die entfernte Aktion lässt sich nicht ausführen; nach dem Ausführen von Enter steht die
/// bereinigte Kopie unter der alten Kennung im Verlauf.
#[tokio::test]
async fn entferntes_system_enter_rueckt_nach_und_verlauf_bleibt_sauber() {
    let r = Arc::new(P::new(ProviderInfo::remote("r", "Remote")));
    let (e, history) = engine(vec![r.clone()]);
    used(&e, "r:alpha").await;
    r.on_refresh(|_, item| {
        let mut item = Item {
            actions: Vec::new(),
            ..item
        }
        .icon(Icon::File(PathBuf::from(
            r"\\host.example.internal\share\x.exe",
        )))
        .action(launch())
        .action({
            let mut open = Action::open("https://alpha.example/now");
            open.icon = Some(Icon::File(PathBuf::from(
                r"\\host.example.internal\s\y.ico",
            )));
            open
        });
        item.id = "r:elsewhere".to_owned();
        item
    });
    let u = last(e.search("")).await.unwrap();
    assert_eq!(u.items.len(), 1);
    let item = &u.items[0].item;
    assert_eq!(item.id, "r:alpha");
    assert_eq!(ids(item), ["open"]);
    assert!(!matches!(item.icon, Some(Icon::File(_))));
    assert!(
        item.actions
            .iter()
            .all(|a| !matches!(a.icon, Some(Icon::File(_))))
    );
    assert!(!u.items[0].confirm_default);

    let err = e.execute("r:alpha", "run", None, "").await.unwrap_err();
    assert!(matches!(err, ExecError::UnknownAction(_)), "{err:?}");
    e.execute("r:alpha", "open", None, "").await.unwrap();
    assert!(r.executed.lock().is_empty(), "Open läuft in der Engine");
    let stored = &history.recent(1).unwrap()[0];
    assert_eq!(stored.id, "r:alpha");
    assert!(!matches!(stored.icon, Some(Icon::File(_))));
    assert_eq!(ids(stored), ["open"]);
}

/// Nur-Lesen: Eine ändernde Aktion vorn fällt wie in der Suche weg, das Ergebnis bleibt mit der
/// nächsten sicheren Aktion als Enter (ohne Nur-Lesen entfiele es ganz, siehe nächsten Test).
#[tokio::test]
async fn nur_lesen_entfernt_die_aendernde_aktion_wie_die_suche() {
    let a = Arc::new(P::new(
        ProviderInfo::local("a", "A").mode(scry_config::AccessMode::ReadOnly),
    ));
    let (e, _) = engine(vec![a.clone()]);
    used(&e, "a:alpha").await;
    a.on_refresh(|_, item| {
        let open = item.actions[0].clone();
        Item {
            actions: vec![
                Action::invoke("stop", "Stop", Risk::Change, serde_json::Value::Null),
                open,
            ],
            ..item
        }
    });
    let u = last(e.search("")).await.unwrap();
    assert_eq!(u.items.len(), 1);
    assert_eq!(ids(&u.items[0].item), ["open"]);
    let err = e.execute("a:alpha", "stop", None, "").await.unwrap_err();
    assert!(matches!(err, ExecError::UnknownAction(_)), "{err:?}");
    assert!(a.executed.lock().is_empty());
}

/// Ohne Nur-Lesen: Eine ändernde Aktion vorn nimmt das Ergebnis heraus, auch wenn eine sichere
/// folgt (die Liste führt auf Enter nur Sicheres aus und rückt nichts nach).
#[tokio::test]
async fn aendernde_enter_aktion_nimmt_das_ergebnis_heraus() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let (e, _) = engine(vec![a.clone()]);
    used(&e, "a:alpha").await;
    a.on_refresh(|_, item| {
        let open = item.actions[0].clone();
        Item {
            actions: vec![
                Action::invoke("stop", "Stop", Risk::Change, serde_json::Value::Null),
                open,
            ],
            ..item
        }
    });
    let u = last(e.search("")).await.unwrap();
    assert!(u.items.is_empty());
}

/// Eine andere Kennung im eigenen Namensraum wird ebenso zurückgesetzt; ausgeführt wird unter
/// der alten.
#[tokio::test]
async fn kennung_im_eigenen_namensraum_bleibt_die_alte() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let (e, _) = engine(vec![a.clone()]);
    used(&e, "a:alpha").await;
    a.on_refresh(|_, mut item| {
        item.id = "beta".to_owned();
        item.actions = vec![Action::invoke(
            "go",
            "Go",
            Risk::Safe,
            serde_json::Value::Null,
        )];
        item
    });
    let u = last(e.search("")).await.unwrap();
    assert_eq!(u.items[0].item.id, "a:alpha");
    e.execute("a:alpha", "go", None, "").await.unwrap();
    assert_eq!(
        a.executed.lock().as_slice(),
        [("alpha".to_owned(), "go".to_owned())]
    );
}

/// Nach einer Panik in `refresh` arbeitet der Provider weiter: Jede leere Eingabe bekommt ihr
/// Update (ohne das Ergebnis), die Suche liefert, und sobald `refresh` wieder geht, steht das
/// Ergebnis wieder in der Liste.
#[tokio::test]
async fn nach_einer_panik_arbeiten_provider_und_engine_weiter() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let (e, _) = engine(vec![a.clone()]);
    used(&e, "a:alpha").await;
    a.on_refresh(|_, _| panic!("refresh kaputt"));
    for _ in 0..3 {
        let u = last(e.search("")).await.unwrap();
        assert!(u.items.is_empty());
        assert!(u.done);
    }
    let u = last(e.search("alpha")).await.unwrap();
    assert_eq!(u.items.len(), 1);
    a.plain();
    let u = last(e.search("")).await.unwrap();
    assert_eq!(
        u.items
            .iter()
            .map(|r| r.item.id.as_str())
            .collect::<Vec<_>>(),
        ["a:alpha"]
    );
    assert_eq!(a.seen.lock().len(), 4);
}
