//! Review-Tests zu Phase 1 (Foundation), Versuch 2 (Commit cdc0878).
//!
//! Gehört als Integrationstest in die Crate `scry-core`
//! (z. B. `crates/core/tests/review_phase1_v2.rs`). Genutzt werden nur Abhängigkeiten, die
//! `scry-core` bereits hat: `scry-config`, `scry-net`, `rusqlite`, `tracing`, `url` sowie aus den
//! Dev-Abhängigkeiten `tokio` und `tempfile`. Netzwerk nur gegen 127.0.0.1.
//!
//! Übernommen aus `review-tests/phase-1-attempt-2.rs`; die früheren `befund_`-Tests bestehen seit
//! dem Nachtrag. Ursprünglicher Hinweis: Tests mit dem Präfix `befund_` beschreiben das **erwartete** Verhalten und schlagen mit dem
//! geprüften Stand fehl; sie belegen den jeweils genannten Befund des Berichts
//! `docs/reviews/phase-1-attempt-2.md`. Alle anderen Tests bestehen und sichern geprüftes
//! Verhalten ab.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use indexmap::IndexMap;
use scry_config::ProviderSettings;
use scry_core::*;
use scry_net::{Http, HttpOptions, RetryPolicy};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::UnboundedReceiver;

// ---------------------------------------------------------------------------------------------
// Hilfen
// ---------------------------------------------------------------------------------------------

/// Provider mit festen Items, der `Invoke`-Aufrufe zählt.
struct P {
    info: ProviderInfo,
    items: Vec<Item>,
    executed: AtomicUsize,
}

impl P {
    fn new(info: ProviderInfo, items: Vec<Item>) -> Self {
        Self {
            info,
            items,
            executed: AtomicUsize::new(0),
        }
    }
}

#[async_trait]
impl Provider for P {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn search(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(self.items.clone())
    }

    async fn execute(
        &self,
        _item_id: &str,
        command: &str,
        _args: &serde_json::Value,
    ) -> Result<ActionOutcome, ProviderError> {
        self.executed.fetch_add(1, Ordering::SeqCst);
        Ok(ActionOutcome::message(command.to_owned()))
    }
}

fn config() -> EngineConfig {
    EngineConfig {
        remote_debounce: Duration::ZERO,
        timeout: Duration::from_millis(500),
        ..EngineConfig::default()
    }
}

fn vm() -> Item {
    Item::new("vm/1", "web")
        .action(Action::open("https://pve.example/"))
        .action(Action::invoke(
            "vm.start",
            "Start",
            Risk::Change,
            serde_json::json!({"vmid": 1}),
        ))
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

/// Minimaler HTTP-Server: antwortet jedem Request mit `response` und hält die Kopfzeilen der
/// Requests fest.
async fn serve(response: String) -> (u16, Arc<Mutex<String>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(String::new()));
    let s = seen.clone();
    let response = Arc::new(response);
    tokio::spawn(async move {
        loop {
            let Ok((mut tcp, _)) = listener.accept().await else {
                return;
            };
            let s = s.clone();
            let response = response.clone();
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
                s.lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buf[..read]));
                let _ = tcp.write_all(response.as_bytes()).await;
                let _ = tcp.shutdown().await;
            });
        }
    });
    (port, seen)
}

fn json_response(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn http(port: u16, follow_redirects: bool) -> Http {
    let base: scry_config::HttpUrl = format!("http://127.0.0.1:{port}/api").parse().unwrap();
    let options = HttpOptions {
        retry: RetryPolicy::NONE,
        timeout: Duration::from_secs(5),
        // Patient (P4v3-N2): a busy machine may take seconds to accept a local connection.
        connect_timeout: Duration::from_secs(30),
        follow_redirects,
        ..HttpOptions::default()
    };
    Http::new("Review", base, &options).unwrap()
}

/// Sammelt alle Tracing-Ereignisse (alle Ebenen) als Text.
struct Capture(Arc<Mutex<String>>);

impl tracing::Subscriber for Capture {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct V<'a>(&'a mut String);
        impl tracing::field::Visit for V<'_> {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                use std::fmt::Write;
                let _ = write!(self.0, "{}={:?} ", field.name(), value);
            }
        }
        let mut s = self.0.lock().unwrap();
        s.push_str(event.metadata().target());
        s.push_str(": ");
        event.record(&mut V(&mut s));
        s.push('\n');
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

// ---------------------------------------------------------------------------------------------
// scry-net: Secrets in Logs und Fehlern
// ---------------------------------------------------------------------------------------------

/// P1v2-M1: `Http::send` schreibt den Fehler mit `tracing::debug!(error = %error, …)` **bevor**
/// `scrub` die registrierten Secrets entfernt. Ein Token, das der Server im Fehlertext
/// zurückgibt, landet so bei `log_level = "debug"` im Klartext in der Logdatei, obwohl der
/// zurückgegebene `NetError` korrekt redigiert ist.
#[tokio::test]
async fn net_debug_log_does_not_contain_echoed_secret() {
    let secret = "hvs.EchoedReviewToken42";
    let body = format!(r#"{{"message":"token {secret} is invalid"}}"#);
    let (port, _) = serve(json_response("400 Bad Request", &body)).await;
    let log = Arc::new(Mutex::new(String::new()));
    let _guard = tracing::subscriber::set_default(Capture(log.clone()));

    let h = http(port, false);
    let req = h
        .secret_header(h.get("x").unwrap(), "X-Vault-Token", secret)
        .unwrap();
    let e = h.json::<serde_json::Value>(req).await.unwrap_err();
    let shown = format!("{e} {e:?}");
    assert!(!shown.contains(secret), "Fehler unredigiert: {shown}");

    let log = log.lock().unwrap().clone();
    println!("{log}");
    assert!(
        !log.contains(secret),
        "das Debug-Log enthält das Secret im Klartext:\n{log}"
    );
}

/// P1v2-N1: `body_message` kürzt den Fehlertext auf 200 Zeichen, `scrub` ersetzt danach nur
/// vollständige Vorkommen. Ein Secret, das über die Kürzungsgrenze reicht, bleibt als Präfix
/// stehen.
#[tokio::test]
async fn net_truncated_error_does_not_leak_secret_prefix() {
    let secret = "Sup3rS3cretTokenValue-0123456789abcdef";
    let body = format!(r#"{{"message":"{}{secret}"}}"#, "x".repeat(190));
    let (port, _) = serve(json_response("400 Bad Request", &body)).await;
    let h = http(port, false);
    h.register_secret(secret);
    let e = h.get_json::<serde_json::Value>("x").await.unwrap_err();
    let shown = e.to_string();
    println!("{shown}");
    assert!(
        !shown.contains(&secret[..9]),
        "Präfix des Secrets im Fehler: {shown}"
    );
}

/// P1v2-N2: Mit `follow_redirects = true` leitet reqwest bei einem Redirect auf einen anderen
/// Ursprung nur `Authorization`/`Cookie` nicht weiter; ein mit `Http::secret_header` gesetzter
/// eigener Header (`X-Vault-Token`, `X-API-Key`, …) geht an das Redirect-Ziel.
#[tokio::test]
async fn net_redirect_does_not_forward_secret_headers() {
    let secret = "hvs.RedirectReviewToken";
    let (target_port, target_seen) = serve(json_response("200 OK", "{}")).await;
    let redirect = format!(
        "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:{target_port}/elsewhere\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    );
    let (port, _) = serve(redirect).await;
    let h = http(port, true);
    let req = h
        .secret_header(h.get("x").unwrap(), "X-Vault-Token", secret)
        .unwrap();
    let _ = h.json::<serde_json::Value>(req).await;
    let seen = target_seen.lock().unwrap().clone();
    println!("{seen}");
    // Seit dem Nachtrag folgt der Client Redirects auf fremde Ursprünge gar nicht mehr; das Ziel
    // wird dann nie erreicht. Wird es doch erreicht, darf das Secret nicht dabei sein.
    assert!(
        !seen
            .to_ascii_lowercase()
            .contains(&secret.to_ascii_lowercase()),
        "Secret-Header an fremden Ursprung weitergegeben:\n{seen}"
    );
}

// ---------------------------------------------------------------------------------------------
// scry-core: Ausführung nach Neukonfiguration, Open-Richtlinie, Audit
// ---------------------------------------------------------------------------------------------

/// P1v2-N3: Seit Runde 2 bleibt die angezeigte Liste nach `set_providers` ausführbar und wird
/// "gegen die neuen Provider-Einstellungen geprüft" – `enabled = false` wird dabei aber nicht
/// beachtet: ein abgeschalteter Provider führt weiter Aktionen aus.
#[tokio::test]
async fn engine_disabled_provider_results_do_not_run() {
    let platform = Arc::new(RecordingPlatform::default());
    let e = Engine::new(platform.clone(), None, config());
    let p: Arc<dyn Provider> = Arc::new(P::new(ProviderInfo::local("p", "P"), vec![vm()]));
    e.set_providers(vec![p.clone()], &IndexMap::new());
    let _ = last(e.search("web")).await;

    let mut o = IndexMap::new();
    o.insert(
        "p".to_owned(),
        ProviderSettings {
            enabled: Some(false),
            ..ProviderSettings::default()
        },
    );
    e.set_providers(vec![p], &o);
    let r = e.execute("p:vm/1", "open", None, "web").await;
    assert!(
        r.is_err() && platform.calls.lock().is_empty(),
        "abgeschalteter Provider hat eine Aktion ausgeführt: {r:?} {:?}",
        platform.calls.lock()
    );
}

/// P1v2-N4: `action_allowed` prüft `Url::parse(target)`, an `Platform::open` geht aber der
/// unveränderte Rohtext. Der Parser entfernt Steuerzeichen/Leerraum am Rand und kodiert Leerzeichen
/// und Anführungszeichen; die Shell bekommt sie im Klartext (Argument-Injection in
/// URL-Handler, deren Kommandozeile `"%1"` nicht sicher zitiert).
#[tokio::test]
async fn engine_remote_open_runs_the_validated_address() {
    let target = "\thttps://ok.example/\" --remote-debugging-port=9222 \"\n";
    let item = Item::new("x", "web").action(Action::open(target));
    let platform = Arc::new(RecordingPlatform::default());
    let e = Engine::new(platform.clone(), None, config());
    e.set_providers(
        vec![Arc::new(P::new(
            ProviderInfo::remote("svc.home", "Svc"),
            vec![item],
        ))],
        &IndexMap::new(),
    );
    let u = last(e.search("web")).await.unwrap();
    assert_eq!(u.items.len(), 1, "das Ziel gilt als http(s)-Adresse");
    e.execute("svc.home:x", "open", None, "web").await.unwrap();
    let expected = url::Url::parse(target).unwrap().to_string();
    assert_eq!(
        *platform.calls.lock(),
        vec![PlatformCall::Open(expected)],
        "die Shell bekommt nicht die geprüfte, normalisierte Adresse"
    );
}

/// P1v2-N5: SECURITY.md: "without a writable audit log it does not run". Ohne
/// History-Datenbank (`history = None`) läuft eine ändernde Aktion trotz `audit_log = true`
/// ohne jeden Eintrag; es gibt nur eine Warnung im Log.
#[tokio::test]
async fn engine_audit_without_history_does_not_run() {
    let platform = Arc::new(RecordingPlatform::default());
    let e = Engine::new(platform, None, config());
    assert!(config().audit);
    let p = Arc::new(P::new(ProviderInfo::local("p", "P"), vec![vm()]));
    e.set_providers(vec![p.clone()], &IndexMap::new());
    let _ = last(e.search("web")).await;
    let r = e.execute("p:vm/1", "vm.start", None, "web").await;
    assert!(
        matches!(r, Err(ExecError::AuditUnavailable(_))) && p.executed.load(Ordering::SeqCst) == 0,
        "ändernde Aktion ohne Audit-Log ausgeführt: {r:?}"
    );
}

/// Besteht: Kann der Audit-Eintrag nicht geschrieben werden (Tabelle fehlt), läuft die Aktion
/// nicht ("fail closed"); sichere Aktionen bleiben möglich.
#[tokio::test]
async fn engine_audit_write_failure_blocks_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    let history = Arc::new(History::open(&path, Duration::from_secs(86_400)).unwrap());
    let platform = Arc::new(RecordingPlatform::default());
    let e = Engine::new(platform.clone(), Some(history), config());
    let p = Arc::new(P::new(ProviderInfo::local("p", "P"), vec![vm()]));
    e.set_providers(vec![p.clone()], &IndexMap::new());
    let _ = last(e.search("web")).await;

    let other = rusqlite::Connection::open(&path).unwrap();
    other.execute_batch("DROP TABLE audit;").unwrap();
    drop(other);

    let r = e.execute("p:vm/1", "vm.start", None, "web").await;
    assert!(matches!(r, Err(ExecError::AuditUnavailable(_))), "{r:?}");
    assert_eq!(p.executed.load(Ordering::SeqCst), 0);
    e.execute("p:vm/1", "open", None, "web").await.unwrap();
    assert_eq!(platform.calls.lock().len(), 1);
}

/// Besteht: Wird ein lokaler Provider zu einem entfernten umkonfiguriert, sind seine angezeigten
/// `Launch`-Aktionen nicht mehr ausführbar.
#[tokio::test]
async fn engine_stale_launch_obeys_new_remote_policy() {
    let item = Item::new("calc", "web").action(Action::new(
        "run",
        "Run",
        Risk::Safe,
        ActionKind::Launch {
            program: "calc.exe".into(),
            args: vec![],
            cwd: None,
            elevated: false,
        },
    ));
    let platform = Arc::new(RecordingPlatform::default());
    let e = Engine::new(platform.clone(), None, config());
    e.set_providers(
        vec![Arc::new(P::new(
            ProviderInfo::local("p", "P"),
            vec![item.clone()],
        ))],
        &IndexMap::new(),
    );
    let _ = last(e.search("web")).await;
    e.set_providers(
        vec![Arc::new(P::new(ProviderInfo::remote("p", "P"), vec![item]))],
        &IndexMap::new(),
    );
    let r = e.execute("p:calc", "run", None, "web").await;
    assert!(matches!(r, Err(ExecError::NotAllowed(_))), "{r:?}");
    assert!(platform.calls.lock().is_empty());
}

/// Besteht: Ein Bestätigungstoken ist an Item und Aktion gebunden; ein Token eines anderen
/// Items bestätigt nichts.
#[tokio::test]
async fn engine_confirmation_token_is_bound_to_the_item() {
    let a = Item::new("a", "web a").action(Action::invoke(
        "vm.stop",
        "Stop",
        Risk::Dangerous,
        serde_json::Value::Null,
    ));
    let b = Item::new("b", "web b").action(Action::invoke(
        "vm.stop",
        "Stop",
        Risk::Dangerous,
        serde_json::Value::Null,
    ));
    let platform = Arc::new(RecordingPlatform::default());
    let history = Arc::new(History::in_memory(Duration::from_secs(86_400)).unwrap());
    let e = Engine::new(platform, Some(history), config());
    let p = Arc::new(P::new(ProviderInfo::local("p", "P"), vec![a, b]));
    e.set_providers(vec![p.clone()], &IndexMap::new());
    let _ = last(e.search("web")).await;
    let Err(ExecError::ConfirmationRequired { token, .. }) =
        e.execute("p:a", "vm.stop", None, "web").await
    else {
        panic!("Bestätigung erwartet");
    };
    let r = e.execute("p:b", "vm.stop", Some(&token), "web").await;
    assert!(
        matches!(r, Err(ExecError::ConfirmationRequired { .. })),
        "{r:?}"
    );
    assert_eq!(p.executed.load(Ordering::SeqCst), 0);
}

// ---------------------------------------------------------------------------------------------
// scry-config: Diagnosen wiederholen keine Secrets
// ---------------------------------------------------------------------------------------------

/// Besteht: Weder TOML-Syntaxfehler noch Typfehler in einem Secret-Feld zitieren den Wert.
#[test]
fn config_secret_fields_are_never_echoed() {
    let cases = [
        (
            "ghp_16C7e42F292c6912E7710c838347Ae178B4a",
            "ghp_16C7e42F292c6912E7710c838347Ae178B4a",
        ),
        ("1979-05-27T07:32:00Z", "1979-05-27"),
        ("[\"hvs.ArraySecret\"]", "hvs.ArraySecret"),
        ("{ v = \"hvs.TableSecret\" }", "hvs.TableSecret"),
        ("\"hvs.Unterminated", "hvs.Unterminated"),
        ("-12345678.5", "12345678"),
        ("\"Passw0rd!:x\"", "Passw0rd"),
    ];
    for (value, secret) in cases {
        let text = format!("[vault]\nurl = \"https://vault.example.internal\"\ntoken = {value}\n");
        let l = scry_config::load_str(&text);
        assert!(l.config.vault.is_none(), "{value}");
        for d in &l.diagnostics {
            println!("{value}: {d}");
            assert!(!d.message.contains(secret), "{value}: {}", d.message);
        }
    }
}

/// P1v2-N6 (Rest von P1-N1): Eine Zahl außerhalb des i64-Bereichs (langes numerisches Token)
/// macht schon das TOML-Parsen scheitern; die Meldung des Parsers zitiert die Zahl.
#[test]
fn config_large_numeric_secret_is_not_echoed() {
    let l = scry_config::load_str(
        "[vault]\nurl = \"https://vault.example.internal\"\ntoken = 99999999999999999999\n",
    );
    let msg = &l.diagnostics[0].message;
    println!("{msg}");
    assert!(!msg.contains("99999999999999999999"), "{msg}");
}
