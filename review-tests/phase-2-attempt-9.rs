//! Reviewer-Tests Phase 2, Nachtrag (Versuch 9), Rust.
//!
//! Gehört nach `app/tests/review_phase2_v9.rs` (Bericht: docs/reviews/phase-2-attempt-9.md).
//! Geprüfter Stand: `21186dd` (Behebungen aus `d068804`: `Engine::set_runtime`, Texte).
//!
//! Tests mit dem Präfix `befund_` beschreiben das erwartete Verhalten und schlagen am geprüften
//! Stand fehl; sie belegen die Befunde des Berichts. Die übrigen bestehen und sichern ab.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use indexmap::IndexMap;
use parking_lot::Mutex;
use scry_config::SecretRef;
use scry_core::platform::RecordingPlatform;
use scry_core::{
    Action, Engine, EngineConfig, Item, Provider, ProviderError, ProviderInfo, Query, SearchUpdate,
    async_trait,
};
use tokio::sync::mpsc::UnboundedReceiver;

/// Eine Quelle, die festhält, auf welchem Faden sie sucht.
struct Probe {
    threads: Mutex<Vec<String>>,
    delay: Duration,
}

impl Probe {
    fn new(delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            threads: Mutex::new(Vec::new()),
            delay,
        })
    }
}

#[async_trait]
impl Provider for Probe {
    fn info(&self) -> ProviderInfo {
        ProviderInfo::local("probe", "Probe")
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        let name = std::thread::current().name().unwrap_or("").to_owned();
        self.threads.lock().push(name);
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        Ok(vec![
            Item::new("docker-01", "docker-01").action(Action::open("https://docker.example")),
        ])
    }
}

fn config() -> EngineConfig {
    EngineConfig {
        remote_debounce: Duration::ZERO,
        ..EngineConfig::default()
    }
}

/// Wie die Tauri-Laufzeit: mehrere Fäden, Zeit und E/A an.
fn app_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

fn engine_with(probe: Arc<Probe>) -> Engine {
    let engine = Engine::new(Arc::new(RecordingPlatform::default()), None, config());
    engine.set_providers(vec![probe], &IndexMap::new());
    engine
}

/// Alle Updates bis `done` (oder bis der Empfänger endet), ohne selbst in einer Laufzeit zu sein.
fn drain(mut rx: UnboundedReceiver<SearchUpdate>) -> Vec<SearchUpdate> {
    let mut out = Vec::new();
    while let Some(u) = rx.blocking_recv() {
        let done = u.done;
        out.push(u);
        if done {
            break;
        }
    }
    out
}

fn ids(u: &SearchUpdate) -> Vec<&str> {
    u.items.iter().map(|r| r.item.id.as_str()).collect()
}

// ---------------------------------------------------------------------------------------------
// Engine::set_runtime (P2v8-N1)
// ---------------------------------------------------------------------------------------------

/// Der Weg der App: Die Engine entsteht auf dem Hauptfaden ohne Laufzeit (`run()` in
/// `app/src/lib.rs`), bekommt die Laufzeit mit `set_runtime`, und der synchrone Befehl `search`
/// ruft sie auf dem Hauptfaden auf, ohne einen Kontext zu betreten. Ergebnisse kommen, die
/// Quelle läuft auf einem Faden der Laufzeit, nicht auf dem Hauptfaden.
#[test]
fn die_suche_vom_hauptfaden_laeuft_auf_der_laufzeit_der_app() {
    let probe = Probe::new(Duration::ZERO);
    let engine = engine_with(probe.clone());
    let rt = app_runtime();
    engine.set_runtime(rt.handle().clone());
    assert!(
        tokio::runtime::Handle::try_current().is_err(),
        "Testfaden ohne Laufzeit"
    );
    let updates = drain(engine.search("docker"));
    let last = updates.last().expect("mindestens ein Update");
    assert!(last.done);
    assert_eq!(ids(last), ["probe:docker-01"]);
    let threads = probe.threads.lock().clone();
    assert_eq!(threads.len(), 1);
    let main = std::thread::current().name().unwrap_or("").to_owned();
    assert_ne!(
        threads[0], main,
        "die Quelle lief auf dem aufrufenden Faden"
    );
}

/// Eine neue Suche vom Hauptfaden bricht die laufende ab: Deren Empfänger endet ohne `done`,
/// die neue liefert. Wie vorher mit betretenem Kontext.
#[test]
fn eine_neue_suche_vom_hauptfaden_bricht_die_alte_ab() {
    let probe = Probe::new(Duration::from_millis(300));
    let engine = engine_with(probe);
    let rt = app_runtime();
    engine.set_runtime(rt.handle().clone());
    let first = engine.search("docker");
    std::thread::sleep(Duration::from_millis(50));
    let second = engine.search("docker 01");
    let old = drain(first);
    assert!(old.iter().all(|u| !u.done), "die alte Suche lief zu Ende");
    let new = drain(second);
    assert!(new.last().unwrap().done);
}

/// Wer in einer Laufzeit ist, sucht in dieser (`try_current` zuerst), auch wenn die Engine eine
/// andere kennt. So bleibt `#[tokio::test]` gültig.
#[test]
fn in_einer_laufzeit_sucht_die_engine_in_dieser() {
    let probe = Probe::new(Duration::ZERO);
    let engine = engine_with(probe.clone());
    let app = app_runtime();
    engine.set_runtime(app.handle().clone());
    let local = tokio::runtime::Builder::new_current_thread()
        .thread_name("eigene-laufzeit")
        .enable_all()
        .build()
        .unwrap();
    let updates = local.block_on(async {
        let mut rx = engine.search("docker");
        let mut out = Vec::new();
        while let Some(u) = rx.recv().await {
            let done = u.done;
            out.push(u);
            if done {
                break;
            }
        }
        out
    });
    assert!(updates.last().unwrap().done);
    let threads = probe.threads.lock().clone();
    assert!(
        !threads[0].starts_with("tokio-runtime-worker"),
        "lief auf der Laufzeit der Engine statt der des Aufrufers: {threads:?}"
    );
}

/// Ohne jede Laufzeit: keine Panik mehr, der Empfänger endet sofort, ohne ein Update. Das ist
/// der dokumentierte Rückfall („logged as an error“). In der App ist er nicht erreichbar,
/// solange `set_runtime` in `run()` steht; fehlt die Zeile, zeigt der Launcher keine Ergebnisse
/// und keine Meldung, und kein Test bemerkt es (siehe P2v9-N1).
#[test]
fn ohne_laufzeit_endet_der_empfaenger_sofort_ohne_update() {
    let probe = Probe::new(Duration::ZERO);
    let engine = engine_with(probe.clone());
    let updates = drain(engine.search("docker"));
    assert!(updates.is_empty());
    assert!(
        probe.threads.lock().is_empty(),
        "die Quelle wurde nicht gefragt"
    );
}

/// Der übernommene Test `die_suche_braucht_keinen_kontext_vom_aufrufer` (v8) besteht schon
/// deshalb, weil die Suche ohne Laufzeit nichts tut: Er baut eine Laufzeit, gibt sie der Engine
/// aber nicht. Ein Test, der den Weg der App sichert, muss Ergebnisse verlangen (wie
/// `die_suche_vom_hauptfaden_laeuft_auf_der_laufzeit_der_app` oben und
/// `a_search_outside_the_runtime_runs_on_the_engines_own` in `crates/core/tests/engine.rs`).
#[test]
fn der_test_aus_versuch_8_besteht_auch_ohne_ergebnis() {
    let _rt = app_runtime();
    let probe = Probe::new(Duration::ZERO);
    let engine = engine_with(probe.clone());
    let updates = std::thread::spawn(move || drain(engine.search("x")))
        .join()
        .unwrap();
    assert!(updates.is_empty(), "keine Panik, aber auch keine Suche");
    assert!(probe.threads.lock().is_empty());
}

// ---------------------------------------------------------------------------------------------
// Regeln der Verweise (P2v8-N3)
// ---------------------------------------------------------------------------------------------

/// Das Backend schneidet mit `str::trim` ab, und das kennt U+0085 als Leerraum: `credman:scry/a`
/// gefolgt von U+0085 gilt als `scry/a`. Die Oberfläche (`String.prototype.trim` kennt U+0085
/// nicht) meldet dasselbe als Steuerzeichen; siehe `phase-2-attempt-9.test.ts`.
#[test]
fn backend_schneidet_u0085_am_rand_ab() {
    let r = SecretRef::from_str("credman:scry/a\u{85}").unwrap();
    assert_eq!(r, SecretRef::from_str("credman:scry/a").unwrap());
    assert!(SecretRef::from_str("credman:scry/a\u{85}b").is_err());
    // 128 Umlaute sind 256 Bytes, 129 zu viel; die Meldung spricht von „Zeichen“.
    assert!(SecretRef::from_str(&format!("credman:{}", "ä".repeat(128))).is_ok());
    let err = SecretRef::from_str(&format!("credman:{}", "ä".repeat(129))).unwrap_err();
    assert!(err.to_string().contains("printable characters"), "{err}");
}
