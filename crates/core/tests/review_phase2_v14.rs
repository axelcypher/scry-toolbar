//! Reviewer-Tests (P2v14), übernommen aus review-tests/phase-2-attempt-14.rs (Bericht: docs/reviews/phase-2-attempt-14.md).
//! Die Tests zu den Befunden (vorher mit dem Präfix `befund_`) bestehen nach der Behebung;
//! die übrigen sind Gegenproben. Kopf des Reviewers:
//!
// Reviewer-Tests Phase 2 (Launcher shell), Versuch 14 (Nachtrag, Zuletzt verwendet/Panel).
//
// Geprüfter Stand: 8f9bb6e (Zweig recent-and-panel). Gehört nach
// crates/core/tests/review_phase2_v14.rs. Tests mit dem Präfix `befund_` beschreiben das
// ERWARTETE Verhalten und schlagen mit diesem Stand fehl; sie belegen Befunde in
// docs/reviews/phase-2-attempt-14.md. Die übrigen Tests sind Gegenproben und bestehen.
//
// Gegenstand ist `Provider::refresh` im Pfad der Liste „Zuletzt verwendet“ (`recent_items`).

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

// --- Gegenproben (bestehen) ---------------------------------------------------------------------

/// `refresh` bekommt die eigene Kennung ohne Präfix, nur der eigene Provider wird gefragt, und
/// ohne eigene Umsetzung bleibt die Kopie, wie sie war.
#[tokio::test]
async fn refresh_bekommt_die_eigene_kennung_und_der_standard_laesst_die_kopie() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let b = Arc::new(P::new(ProviderInfo::local("b.x", "B")));
    let (e, history) = engine(vec![a.clone(), b.clone()]);
    used(&e, "b.x:alpha").await;
    let u = last(e.search("")).await.unwrap();
    assert_eq!(a.seen.lock().as_slice(), [] as [String; 0]);
    assert_eq!(b.seen.lock().as_slice(), ["alpha"]);
    assert_eq!(u.items.len(), 1);
    assert_eq!(u.items[0].item, history.recent(1).unwrap()[0]);
}

/// Eine gefährliche Aktion, die `refresh` hinten anhängt, kommt nicht in die Liste und lässt
/// sich auch nicht ausführen; eine leere Aktionsliste nimmt das Ergebnis heraus.
#[tokio::test]
async fn refresh_schmuggelt_keine_gefaehrliche_aktion_ein() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let (e, _) = engine(vec![a.clone()]);
    used(&e, "a:alpha").await;
    a.on_refresh(|_, item| {
        item.action(Action::invoke(
            "wipe",
            "Wipe",
            Risk::Dangerous,
            serde_json::Value::Null,
        ))
    });
    let u = last(e.search("")).await.unwrap();
    let ids: Vec<_> = u.items[0]
        .item
        .actions
        .iter()
        .map(|a| a.id.as_str())
        .collect();
    assert_eq!(ids, ["open"]);
    let err = e.execute("a:alpha", "wipe", None, "").await.unwrap_err();
    assert!(matches!(err, ExecError::UnknownAction(_)), "{err:?}");
    assert!(a.executed.lock().is_empty());

    a.on_refresh(|_, mut item| {
        item.actions.clear();
        item
    });
    let u = last(e.search("")).await.unwrap();
    assert!(u.items.is_empty());
}

/// Ein Ergebnis eines ausgeschalteten Providers wird gar nicht erst aufgefrischt.
#[tokio::test]
async fn ausgeschalteter_provider_wird_nicht_gefragt() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let (e, _) = engine(vec![a.clone()]);
    used(&e, "a:alpha").await;
    let mut off = IndexMap::new();
    off.insert(
        "a".to_owned(),
        scry_config::ProviderSettings {
            enabled: Some(false),
            ..Default::default()
        },
    );
    e.set_providers(vec![a.clone()], &off);
    let u = last(e.search("")).await.unwrap();
    assert!(u.items.is_empty());
    assert!(a.seen.lock().is_empty());
}

// --- Befunde (schlagen fehl) --------------------------------------------------------------------

/// P2v14-M1 (a): Die Suche setzt die Kennung selbst (`<provider>:<id>`), ein Provider kann keine
/// fremde vergeben. `refresh` dagegen kann die Kennung frei ändern, auch in den Namensraum eines
/// anderen Providers. Der Cache ordnet `b:victim` dann Provider `a` zu, und ausgeführt wird bei
/// `a` mit der fremden Kennung; `History::record` speichert den Eintrag unter `b:victim`, beim
/// nächsten Mal frischt ihn `b` auf und führt ihn aus. Erwartet: Die Engine behält die Kennung
/// der Kopie.
#[tokio::test]
async fn p2v14_m1_refresh_kann_die_kennung_nicht_aendern() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let b = Arc::new(P::new(ProviderInfo::local("b", "B")));
    let (e, _) = engine(vec![a.clone(), b.clone()]);
    used(&e, "a:alpha").await;
    a.on_refresh(|_, mut item| {
        item.id = "b:victim".to_owned();
        item
    });
    let u = last(e.search("")).await.unwrap();
    assert_eq!(
        u.items
            .iter()
            .map(|r| r.item.id.as_str())
            .collect::<Vec<_>>(),
        ["a:alpha"],
        "refresh darf die Kennung nicht ändern"
    );
}

/// P2v14-M1 (b): Für entfernte Systeme filtert die Suche (`rank_batch`) Aktionen, die nicht
/// erlaubt sind (`action_allowed`: Programme starten, lokale Dateien), und entfernt lokale
/// Symbolpfade (`strip_local_references`: ein `\\host\share`-Pfad ließe Windows mit den
/// Anmeldedaten des Nutzers verbinden). Das Ergebnis von `refresh` geht an beidem vorbei.
/// Erwartet: dieselbe Behandlung wie in der Suche.
#[tokio::test]
async fn p2v14_m1_refresh_eines_entfernten_systems_wird_wie_die_suche_bereinigt() {
    let a = Arc::new(P::new(ProviderInfo::remote("r", "Remote")));
    let (e, _) = engine(vec![a.clone()]);
    used(&e, "r:alpha").await;
    a.on_refresh(|_, item| {
        item.icon(Icon::File(PathBuf::from(
            r"\\host.example.internal\share\x.exe",
        )))
        .action(Action::new(
            "run",
            "Run",
            Risk::Safe,
            ActionKind::Launch {
                program: r"C:\Windows\System32\notepad.exe".into(),
                args: Vec::new(),
                cwd: None,
                elevated: false,
            },
        ))
    });
    let u = last(e.search("")).await.unwrap();
    let item = &u.items[0].item;
    assert!(
        !matches!(item.icon, Some(Icon::File(_))),
        "lokaler Symbolpfad eines entfernten Systems: {:?}",
        item.icon
    );
    assert!(
        item.actions.iter().all(|a| a.id != "run"),
        "nicht erlaubte Aktion im Panel: {:?}",
        item.actions.iter().map(|a| &a.id).collect::<Vec<_>>()
    );
}

/// P2v14-N1: Eine Panik in einer Suche wird gefangen (`panicking_provider_is_reported_as_failed`).
/// `refresh` läuft synchron im Suchauftrag: Eine Panik dort beendet ihn, und der Launcher bekommt
/// für die leere Eingabe gar kein Update (er zeigt weiter die vorige Liste). Erwartet: Die
/// übrigen zuletzt verwendeten Ergebnisse kommen an.
#[tokio::test]
async fn p2v14_n1_panik_in_refresh_laesst_die_liste_nicht_ausfallen() {
    let a = Arc::new(P::new(ProviderInfo::local("a", "A")));
    let b = Arc::new(P::new(ProviderInfo::local("b", "B")));
    let (e, _) = engine(vec![a.clone(), b.clone()]);
    used(&e, "a:alpha").await;
    used(&e, "b:alpha").await;
    b.on_refresh(|_, _| panic!("refresh kaputt"));
    let u = last(e.search("")).await;
    assert!(u.is_some(), "kein Update für die leere Eingabe");
    assert_eq!(
        u.unwrap()
            .items
            .iter()
            .map(|r| r.item.id.as_str())
            .collect::<Vec<_>>(),
        ["a:alpha"]
    );
}
