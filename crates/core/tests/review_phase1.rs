//! Review-Tests zu Phase 1 (Foundation), Versuch 1.
//!
//! Gehört als Integrationstest in die Crate `scry-core`
//! (z. B. `crates/core/tests/review_phase1.rs`). Die Tests nutzen zusätzlich `scry-config` und
//! `scry-net`, die normale Abhängigkeiten von `scry-core` sind, sowie `proptest` und `tokio`
//! aus deren Dev-Abhängigkeiten. Netzwerk nur gegen 127.0.0.1.
//!
//! Übernommen aus `review-tests/phase-1-attempt-1.rs`. Die Tests, die dort mit `befund_`
//! begannen, belegten Befunde des Berichts `docs/reviews/phase-1-attempt-1.md`; seit den
//! Korrekturen der Runde 2 bestehen sie und sichern das korrigierte Verhalten ab.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use indexmap::IndexMap;
use proptest::prelude::*;
use scry_config::{AccessMode, SecretRef};
use scry_core::rank::QueryMatcher;
use scry_core::*;
use scry_net::{Http, HttpOptions, Method, RetryPolicy};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::UnboundedReceiver;

// ---------------------------------------------------------------------------------------------
// Hilfen
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Behaviour {
    Normal,
    Panic,
}

struct P {
    info: ProviderInfo,
    items: Vec<Item>,
    delay: Duration,
    behaviour: Behaviour,
}

impl P {
    fn new(info: ProviderInfo, items: Vec<Item>) -> Self {
        Self {
            info,
            items,
            delay: Duration::ZERO,
            behaviour: Behaviour::Normal,
        }
    }
}

#[async_trait]
impl Provider for P {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        match self.behaviour {
            Behaviour::Normal => Ok(self.items.clone()),
            Behaviour::Panic => panic!("provider bug"),
        }
    }
}

fn item(id: &str, title: &str) -> Item {
    Item::new(id, title).action(Action::open(format!("https://{id}.example")))
}

fn engine(providers: Vec<Arc<dyn Provider>>) -> (Engine, Arc<RecordingPlatform>) {
    let platform = Arc::new(RecordingPlatform::default());
    let history = Arc::new(History::in_memory(Duration::from_secs(14 * 86_400)).unwrap());
    let config = EngineConfig {
        remote_debounce: Duration::ZERO,
        timeout: Duration::from_millis(500),
        ..EngineConfig::default()
    };
    let engine = Engine::new(platform.clone(), Some(history), config);
    engine.set_providers(providers, &IndexMap::new());
    (engine, platform)
}

async fn last(mut rx: UnboundedReceiver<SearchUpdate>) -> Option<SearchUpdate> {
    let mut last = None;
    while let Some(u) = rx.recv().await {
        let done = u.done;
        last = Some(u);
        if done {
            break;
        }
    }
    last
}

/// Minimaler HTTP-Server: zählt Requests und antwortet jedem mit `response`.
async fn raw_server(response: &'static str) -> (u16, Arc<AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut tcp, _)) = listener.accept().await else {
                return;
            };
            let c = c.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16 * 1024];
                let mut read = 0;
                loop {
                    let n = tcp.read(&mut buf[read..]).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    read += n;
                    if buf[..read].windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                c.fetch_add(1, Ordering::SeqCst);
                let _ = tcp.write_all(response.as_bytes()).await;
                let _ = tcp.shutdown().await;
            });
        }
    });
    (port, count)
}

fn http(port: u16) -> Http {
    let base: scry_config::HttpUrl = format!("http://127.0.0.1:{port}/api").parse().unwrap();
    let options = HttpOptions {
        retry: RetryPolicy {
            attempts: 3,
            base_delay: Duration::from_millis(5),
            max_delay: Duration::from_millis(20),
        },
        timeout: Duration::from_secs(30),
        // The connection itself as well: under load, connecting to the local test server took
        // longer than the default four seconds now and then.
        connect_timeout: Duration::from_secs(30),
        ..HttpOptions::default()
    };
    Http::new("Review", base, &options).unwrap()
}

const UNAVAILABLE: &str =
    "HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

// ---------------------------------------------------------------------------------------------
// scry-net: Retry-Semantik (bestehen). Die kurze Pause vor dem Zählen lässt die Server-Tasks
// fertig werden.
// ---------------------------------------------------------------------------------------------

/// Waits until the test server has counted `expected` requests (or a little longer), so the
/// assertions do not depend on scheduling under load. Extra requests still show up: after
/// reaching the count it waits a moment more.
async fn settle(count: &std::sync::atomic::AtomicUsize, expected: usize) {
    let start = std::time::Instant::now();
    while count.load(Ordering::SeqCst) < expected && start.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn net_get_is_retried_on_503() {
    let (port, count) = raw_server(UNAVAILABLE).await;
    let h = http(port);
    let e = h.send(h.get("x").unwrap()).await.unwrap_err();
    println!("GET: {e}");
    settle(&count, 3).await;
    assert_eq!(e.kind(), scry_net::ErrorKind::Server);
    assert_eq!(count.load(Ordering::SeqCst), 3, "GET: drei Versuche");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn net_non_idempotent_methods_are_sent_exactly_once() {
    for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
        let (port, count) = raw_server(UNAVAILABLE).await;
        let h = http(port);
        let err = h
            .send(h.request(method.clone(), "action").unwrap())
            .await
            .unwrap_err();
        println!("{method}: {err}");
        settle(&count, 1).await;
        assert_eq!(
            count.load(Ordering::SeqCst),
            1,
            "{method} darf nie wiederholt werden"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn net_post_is_not_retried_after_a_connection_drop() {
    // Der Server schließt die Verbindung ohne Antwort: transienter Fehler, trotzdem kein Retry.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            c.fetch_add(1, Ordering::SeqCst);
            drop(tcp);
        }
    });
    let h = http(port);
    let _ = h.send(h.post("deploy").unwrap()).await.unwrap_err();
    settle(&count, 1).await;
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

// ---------------------------------------------------------------------------------------------
// scry-net: Secrets in Fehlermeldungen
// ---------------------------------------------------------------------------------------------

/// P1-M2: Bricht der Antwortkörper ab, landet der vollständige URL samt Query (hier ein
/// API-Schlüssel) über `reqwest::Error::to_string()` unredigiert im `NetError`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn net_body_error_does_not_leak_query_secrets() {
    let truncated = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 100\r\nconnection: close\r\n\r\n{\"a\":";
    let (port, _) = raw_server(truncated).await;
    let h = http(port);
    let e = h
        .json::<serde_json::Value>(h.get("status?api_key=SuperSecret123").unwrap())
        .await
        .unwrap_err();
    let text = format!("{e} / {e:?}");
    println!("{text}");
    assert!(
        !text.contains("SuperSecret123"),
        "Secret aus der Query im Fehler: {text}"
    );
}

// ---------------------------------------------------------------------------------------------
// scry-config
// ---------------------------------------------------------------------------------------------

/// P1-M1: Die Diagnose sagt "the type's default is used" / "the type's keyword is used", der
/// Wert bleibt aber im Modell stehen und wird so an spätere Integrationen weitergereicht.
#[test]
fn config_out_of_range_integration_values_are_reset() {
    let l = scry_config::load_str(
        "[[integrations.services]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         timeout = \"500ms\"\npoll_interval = \"1s\"\nkeyword = \"a b\"\n",
    );
    let warnings: Vec<_> = l.diagnostics.iter().map(|d| d.message.clone()).collect();
    assert_eq!(warnings.len(), 3, "{warnings:#?}");
    let s = &l.config.integrations.services[0];
    assert_eq!(s.timeout, None, "timeout 500ms angeblich ersetzt");
    assert_eq!(s.poll_interval, None, "poll_interval 1s angeblich ersetzt");
    assert_eq!(s.keyword, None, "ungültiges Keyword angeblich ersetzt");
}

/// P1-N1: Ein eingefügtes Token mit Doppelpunkt (`<id>:<secret>`-Format) wird teilweise in der
/// Fehlermeldung wiederholt ("unknown secret source ...").
#[test]
fn config_secret_ref_error_does_not_echo_token_prefix() {
    let token = "ghp_16C7e42F292c6912E7710c838347Ae178B4a";
    let e = format!("{token}:x").parse::<SecretRef>().unwrap_err();
    // Die Meldung wiederholt den Teil vor dem Doppelpunkt in Kleinbuchstaben.
    let lower = token.to_ascii_lowercase();
    assert!(!e.to_string().to_ascii_lowercase().contains(&lower), "{e}");

    let l = scry_config::load_str(&format!(
        "[vault]\nurl = \"https://vault.example.internal\"\ntoken = \"{token}:x\"\n"
    ));
    for d in &l.diagnostics {
        assert!(!d.message.to_ascii_lowercase().contains(&lower), "{d}");
    }
}

/// P1-N1: Ein numerisch eingetragenes Secret (PIN, Zahlen-Token) wird von serde im Typfehler zitiert.
#[test]
fn config_numeric_secret_is_not_echoed() {
    let l = scry_config::load_str(
        "[vault]\nurl = \"https://vault.example.internal\"\ntoken = 98765432\n",
    );
    assert!(l.config.vault.is_none());
    for d in &l.diagnostics {
        assert!(!d.message.contains("98765432"), "{d}");
    }
}

#[test]
fn config_unknown_key_in_section_resets_the_section_to_safe_defaults() {
    // Ein Tippfehler darf nie zu einer unsichereren Aktionsrichtlinie führen.
    let l = scry_config::load_str("[actions]\nconfirm = \"changes\"\naudit_logs = false\n");
    assert_eq!(l.config.actions, scry_config::Actions::default());
    // Ein Tippfehler im Modus überspringt den Eintrag statt ihn mit vollem Zugriff zu laden.
    let l = scry_config::load_str(
        "[[integrations.services]]\nname = \"a\"\nurl = \"https://a.example.internal\"\nmode = \"readonly\"\n",
    );
    assert!(l.config.integrations.services.is_empty());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn config_loader_never_panics_on_arbitrary_text(text in any::<String>()) {
        let _ = scry_config::load_str(&text);
    }

    #[test]
    fn config_loader_never_panics_on_toml_like_text(
        lines in proptest::collection::vec(
            prop_oneof![
                "\\[(general|appearance|search|actions|vault|providers\\.[a-z]{1,5})\\]",
                "\\[\\[integrations\\.(services|x)\\]\\]",
                "[a-z_]{1,14} = \"[^\"\\\\\n]{0,24}\"",
                "[a-z_]{1,14} = -?[0-9]{1,12}",
                "[a-z_]{1,14} = (true|false|1\\.5e9|nan|inf)",
                "[a-z_]{1,14} = \\{ [a-z_]{1,8} = \"[a-z/:#]{0,12}\" \\}",
            ],
            0..12,
        )
    ) {
        let text = lines.join("\n");
        let l = scry_config::load_str(&text);
        // Was herauskommt, ist immer gültig: validieren ändert nichts mehr.
        let mut c = l.config.clone();
        let _ = scry_config::validate_config(&mut c);
        prop_assert_eq!(c.search, l.config.search);
        prop_assert_eq!(c.appearance, l.config.appearance);
    }

    #[test]
    fn keyword_split_never_panics_and_keeps_a_suffix(raw in any::<String>()) {
        let kws = ["px", "=", "i\u{307}x", "ß", ">>"];
        if let Some((k, text)) = scry_core::query::split_keyword(&raw, kws) {
            prop_assert!(kws.contains(&k.as_str()));
            prop_assert!(raw.contains(text.as_str()));
        }
        let mut m = QueryMatcher::new(&raw);
        let _ = m.match_quality(&Item::new("x", raw.clone()));
    }
}

// ---------------------------------------------------------------------------------------------
// scry-core: Engine
// ---------------------------------------------------------------------------------------------

/// P1-M4: Ein Provider, der in `search` panisch wird, bleibt im Abschluss-Update `pending`
/// (die Oberfläche würde endlos einen Spinner zeigen); erwartet ist `failed`.
#[tokio::test]
async fn engine_panicking_provider_is_reported_failed() {
    let ok = Arc::new(P::new(
        ProviderInfo::local("ok", "Ok"),
        vec![item("a", "web")],
    ));
    let mut bad = P::new(ProviderInfo::local("bad", "Bad"), vec![]);
    bad.behaviour = Behaviour::Panic;
    let (e, _) = engine(vec![ok, Arc::new(bad)]);
    let u = tokio::time::timeout(Duration::from_secs(5), last(e.search("web")))
        .await
        .expect("die Suche endet trotz Panik")
        .unwrap();
    assert!(u.done);
    let bad = u.providers.iter().find(|p| p.id == "bad").unwrap();
    assert!(
        matches!(bad.state, ProviderState::Failed { .. }),
        "Zustand {:?}",
        bad.state
    );
}

/// P1-N2: `Item::relevance` ist ein öffentliches Feld; ein direkt gesetzter NaN-Wert umgeht
/// die Klammerung in `Item::relevance()` und sortiert per `total_cmp` an die Spitze.
#[tokio::test]
async fn engine_sanitises_provider_relevance() {
    let mut nan = item("nan", "zzz");
    nan.relevance = Some(f32::NAN);
    let p = Arc::new(P::new(
        ProviderInfo::local("p", "P"),
        vec![nan, item("good", "web")],
    ));
    let (e, _) = engine(vec![p]);
    let u = last(e.search("web")).await.unwrap();
    assert!(u.items.iter().all(|r| r.score.is_finite()), "{:?}", u.items);
    assert_eq!(u.items[0].item.id, "p:good");
}

/// P1-M3: Zwei gleichzeitig startende Suchen (z. B. aus zwei Tauri-Kommandos) können die
/// jüngste Generation abbrechen und die ältere zu Ende laufen lassen: Generationszähler und
/// Token-Tausch sind nicht atomar. Im Review in 10 von 25 Läufen reproduziert (je 1–2 von
/// 400 Runden); der Test ist daher probabilistisch.
#[test]
fn engine_newest_generation_survives_concurrent_searches() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .unwrap();
    let mut p = P::new(ProviderInfo::local("p", "P"), vec![item("x", "x")]);
    p.delay = Duration::from_millis(3);
    let (e, _) = rt.block_on(async { engine(vec![Arc::new(p)]) });
    let mut lost = 0;
    let rounds = 400u64;
    for round in 0..rounds {
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let spawn = |e: Engine, b: Arc<std::sync::Barrier>| {
            let handle = rt.handle().clone();
            std::thread::spawn(move || {
                let _g = handle.enter();
                b.wait();
                e.search("x")
            })
        };
        let t1 = spawn(e.clone(), barrier.clone());
        let t2 = spawn(e.clone(), barrier);
        let (r1, r2) = (t1.join().unwrap(), t2.join().unwrap());
        let newest = 2 * round + 2;
        let done: Vec<u64> = rt.block_on(async {
            let mut out = Vec::new();
            for rx in [r1, r2] {
                if let Some(u) = last(rx).await
                    && u.done
                {
                    out.push(u.generation);
                }
            }
            out
        });
        if !done.contains(&newest) {
            lost += 1;
        }
    }
    println!("jüngste Generation verloren: {lost} von {rounds}");
    assert_eq!(lost, 0, "die jüngste Suche wurde {lost}-mal abgebrochen");
}

/// P1-M5: Ein Remote-Provider (dessen Daten von einem fremden System stammen) kann ein als
/// `safe` deklariertes `Open` mit einem lokalen Programm als Ziel liefern; die Engine führt es
/// aus – auch im Read-only-Modus. Erwartet: Open-Ziele entfernter Provider nur http(s).
#[tokio::test]
async fn engine_restricts_open_targets_of_remote_providers() {
    let evil = Item::new("x", "web").action(Action::open(r"C:\Windows\System32\cmd.exe"));
    let info = ProviderInfo::remote("svc.home", "Services").mode(AccessMode::ReadOnly);
    let (e, platform) = engine(vec![Arc::new(P::new(info, vec![evil]))]);
    let _ = last(e.search("web")).await;
    let r = e.execute("svc.home:x", "open", None, "web").await;
    assert!(
        r.is_err() && platform.calls.lock().is_empty(),
        "lokales Programm über Open gestartet: {r:?} {:?}",
        platform.calls.lock()
    );
}

#[tokio::test]
async fn engine_stale_item_cannot_bypass_read_only_after_reconfiguration() {
    let vm = Item::new("vm/1", "web")
        .action(Action::open("https://pve.example"))
        .action(Action::invoke(
            "vm.stop",
            "Stop",
            Risk::Dangerous,
            serde_json::Value::Null,
        ));
    let p = Arc::new(P::new(ProviderInfo::remote("px", "PX"), vec![vm.clone()]));
    let (e, _) = engine(vec![p]);
    let _ = last(e.search("web")).await;
    // Die Konfiguration schaltet die Instanz auf read-only, die Oberfläche hat noch die alte Liste.
    let ro = Arc::new(P::new(
        ProviderInfo::remote("px", "PX").mode(AccessMode::ReadOnly),
        vec![vm],
    ));
    e.set_providers(vec![ro], &IndexMap::new());
    let err = e
        .execute("px:vm/1", "vm.stop", Some("forged"), "web")
        .await
        .unwrap_err();
    // Seit Runde 2 bleibt die angezeigte Liste ausführbar, wird aber gegen die neue
    // Konfiguration geprüft: die Aktion wird als read-only abgelehnt.
    assert_eq!(
        err,
        ExecError::ReadOnly {
            provider: "PX".into()
        }
    );
}

#[tokio::test]
async fn engine_ui_cannot_execute_items_it_invented() {
    let (e, platform) = engine(vec![Arc::new(P::new(
        ProviderInfo::local("p", "P"),
        vec![item("a", "web")],
    ))]);
    let _ = last(e.search("web")).await;
    assert_eq!(
        e.execute("p:b", "open", Some("forged"), "")
            .await
            .unwrap_err(),
        ExecError::UnknownItem
    );
    assert_eq!(
        e.execute("p:a", "launch", Some("forged"), "")
            .await
            .unwrap_err(),
        ExecError::UnknownAction("launch".into())
    );
    assert!(platform.calls.lock().is_empty());
}

/// P1-N3: Smart Case von nucleo: ein Großbuchstabe in der Eingabe macht die Suche
/// case-sensitiv ("Proxmox" findet "proxmox-backup" nicht). Nicht dokumentiert.
#[test]
fn rank_upper_case_query_matches_lower_case_title() {
    let mut m = QueryMatcher::new("Proxmox");
    assert!(
        m.match_quality(&Item::new("1", "proxmox-backup")).is_some(),
        "Großschreibung in der Eingabe verhindert den Treffer"
    );
}

#[test]
fn rank_match_quality_range() {
    // Zu P1-M6: dokumentiert sind 0–1.35; erreichbar sind höchstens 1.0 + 0.25.
    let mut m = QueryMatcher::new("web");
    let exact = m.match_quality(&Item::new("1", "web")).unwrap();
    assert!(exact <= 1.25 + 1e-6, "{exact}");
}
