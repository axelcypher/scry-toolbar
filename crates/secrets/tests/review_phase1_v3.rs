//! Reviewer-Tests Phase 1 (Nachtrag „Zugangsdaten aus Standardpfaden“), Versuch 3. Geprüfter
//! Stand: 6af93f1.
//!
//! Übernommen aus review-tests/phase-1-attempt-3.rs (Bericht: docs/reviews/phase-1-attempt-3.md).
//! Kein echtes Vault, kein echter Tresor: Vault nur als Attrappe auf 127.0.0.1, der Tresor als
//! `MemoryStore` (ohne Groß-/Kleinschreibung wie Windows).
//!
//! Angepasst nach der Behebung der Befunde; die früheren `befund_`-Tests prüfen jetzt das
//! behobene Verhalten:
//! - P1v3-N1: Scheitert Vault im Übergang, nennt die Meldung zuerst den fehlenden Eintrag.
//! - P1v3-N2: Beim Kürzen bleibt das Update-Token; die weggelassenen Einträge werden genannt.
//! - P1v3-N3: Ziele, die sich nur in Groß-/Kleinschreibung unterscheiden, sind ein Konflikt:
//!   keines der Felder wird gelesen oder gelistet, die Konfiguration meldet beide.
//! - P1v3-N4: Glances und Traefik listen das Passwort nur mit Benutzernamen.
//! - P1v3-N6: Die von Hand schreibbaren Namen folgen der App-Liste aus der Konfiguration
//!   (hingenommen, siehe SECURITY.md); geschrieben wird nur generisch mit Benutzer `latinum`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::print_stdout,
    clippy::type_complexity
)]

use std::collections::BTreeSet;
use std::sync::Arc;

use scry_config::standard::{self, DEFAULTS};
use scry_config::{Config, SecretRef, Severity};
use scry_secrets::app_list::{self, AppList};
use scry_secrets::{CredentialStore, EnvLookup, MemoryStore, SecretString, Secrets};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

fn config(text: &str) -> Config {
    let l = scry_config::load_str(text);
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    l.config
}

fn no_env() -> EnvLookup {
    Arc::new(|_| None)
}

/// Die Tabelle „Standardpfade › Scry“ der gemeinsamen Spezifikation, Zeile für Zeile.
#[test]
fn standard_table_matches_the_specification() {
    let spec: &[(&str, &str, &[(&str, &str)])] = &[
        (
            "proxmox",
            "server/proxmox/api-scry",
            &[("token_id", "TOKEN_ID"), ("token_secret", "TOKEN_SECRET")],
        ),
        (
            "pbs",
            "server/pbs/api-scry",
            &[("token_id", "TOKEN_ID"), ("token_secret", "TOKEN_SECRET")],
        ),
        (
            "komodo",
            "server/komodo/api-scry",
            &[("api_key", "API_KEY"), ("api_secret", "API_SECRET")],
        ),
        (
            "kubernetes",
            "server/{name}/api-scry",
            &[("token", "TOKEN")],
        ),
        ("argocd", "server/argocd/api-scry", &[("token", "TOKEN")]),
        (
            "homeassistant",
            "server/home-assistant/api-scry",
            &[("token", "TOKEN")],
        ),
        (
            "opnsense",
            "server/opnsense/api-scry",
            &[("api_key", "API_KEY"), ("api_secret", "API_SECRET")],
        ),
        (
            "unifi",
            "server/unifi-network/api-scry",
            &[("api_key", "API_KEY")],
        ),
        (
            "synology",
            "server/{name}/api-scry",
            &[("username", "USERNAME"), ("password", "PASSWORD")],
        ),
        (
            "authentik",
            "server/authentik/api-scry",
            &[("token", "TOKEN")],
        ),
        ("gitea", "server/gitea/api-scry", &[("token", "TOKEN")]),
        // Seit 29.11.: GitHub-Tokens immer unter extern/github/<zweck> mit TOKEN (Homelab).
        (
            "github",
            "extern/github/latinum-releases-read",
            &[("token", "TOKEN")],
        ),
        // Nachtrag 29.11.2026 (Entscheidung des Auftraggebers): eigener Pfad für die Client-ID.
        (
            "twitch",
            "windows/scry/oauth",
            &[("client_id", "CLIENT_ID")],
        ),
    ];
    assert_eq!(standard::MOUNT, "apps");
    assert_eq!(DEFAULTS.len(), spec.len());
    for (kind, path, fields) in spec {
        let d = standard::kind_defaults(kind).unwrap_or_else(|| panic!("{kind} fehlt"));
        assert_eq!(d.path, *path, "{kind}");
        assert_eq!(d.fields, *fields, "{kind}");
    }
    // Kein Standard laut Spezifikation.
    for kind in [
        "glances",
        "traefik",
        "docker",
        "vault",
        "uptime_kuma",
        "services",
    ] {
        assert!(standard::kind_defaults(kind).is_none(), "{kind}");
    }
    assert_eq!(standard::UPDATE_TOKEN_TARGET, "latinum/github/releases");
    assert_eq!(
        standard::UPDATE_TOKEN_SOURCE,
        ("apps", "extern/github/latinum-releases-read", "TOKEN")
    );
    assert_eq!(standard::CREDMAN_USER, "latinum");
}

fn segment_ok(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

/// Prüft eine App-Liste nach allen Regeln des Abschnitts „App-Liste (Manifest)“, so wie Castellan
/// sie prüfen soll. Gibt die Ziele zurück.
fn check_app_list(bytes: &[u8]) -> Vec<String> {
    assert!(bytes.len() <= 64 * 1024, "höchstens 64 KB: {}", bytes.len());
    assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "kein BOM");
    let text = std::str::from_utf8(bytes).expect("UTF-8");
    let v: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(v["format"], 1);
    let app = v["app"].as_str().unwrap();
    assert!(
        app.len() <= 32
            && app.starts_with(|c: char| c.is_ascii_lowercase())
            && app
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
        "{app}"
    );
    assert_eq!(app, "scry");
    assert!(v["displayName"].as_str().unwrap().chars().count() <= 40);
    let entries = v["credentials"].as_array().unwrap();
    assert!(entries.len() <= 128);
    let mut targets = Vec::new();
    let mut seen = BTreeSet::new();
    for e in entries {
        let target = e["target"].as_str().unwrap();
        let mount = e["mount"].as_str().unwrap();
        let p = e["path"].as_str().unwrap();
        let field = e["field"].as_str().unwrap();
        let purpose = e["purpose"].as_str().unwrap();
        assert!(target.chars().count() <= 256, "{target}");
        assert!(segment_ok(mount), "{mount}");
        let segments: Vec<&str> = p.split('/').collect();
        assert!((1..=8).contains(&segments.len()), "{p}");
        assert!(segments.iter().all(|s| segment_ok(s)), "{p}");
        assert!(!p.starts_with("data/"), "{p}");
        assert!(
            (1..=64).contains(&field.len()) && segment_ok(field),
            "{field}"
        );
        if target == "latinum/github/releases" {
            assert_eq!(
                (mount, p, field),
                ("apps", "extern/github/latinum-releases-read", "TOKEN")
            );
        } else {
            assert_eq!(target, format!("{mount}/{p}/{field}"));
        }
        assert!(purpose.chars().count() <= 200, "{purpose}");
        assert!(seen.insert(target.to_lowercase()), "doppelt: {target}");
        targets.push(target.to_owned());
    }
    let mut sorted = targets.clone();
    sorted.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    assert_eq!(targets, sorted, "ordinal nach target sortiert");
    targets
}

/// Eine gemischte Konfiguration: Standards, eigene Pfade (Groß/Klein gemischt), `credman:`,
/// `env:`, eine abgeschaltete Integration und ein Name, der kein Pfadsegment sein kann.
#[test]
fn app_list_follows_every_rule_of_the_specification() {
    let c = config(
        r#"
[[integrations.proxmox]]
name = "cluster"
url = "https://pve.example.internal:8006"

[[integrations.proxmox]]
name = "lab"
url = "https://pve2.example.internal:8006"
token_id = "scry@pve!lab"
token_secret = "credman:scry/lab"

[[integrations.kubernetes]]
name = "k3s-prod"
url = "https://k3s.example.internal:6443"

[[integrations.kubernetes]]
name = "nicht als pfad"
url = "https://k3s2.example.internal:6443"

[[integrations.synology]]
name = "ds218j"
url = "https://nas.example.internal:5001"
username = "scry"

[[integrations.argocd]]
name = "argo"
enabled = false
url = "https://argocd.example.internal"

[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "vault:Apps/server/gitea/api-scry#TOKEN"

[[integrations.github]]
name = "gh"
token = "env:GITHUB_TOKEN"

[[integrations.unifi]]
name = "net"
url = "https://unifi.example.internal"
api_key = "vault:kv/data/scry/unifi#key"
"#,
    );
    let bytes = AppList::from_config(&c, true).to_bytes();
    let targets = check_app_list(&bytes);
    assert_eq!(
        targets,
        [
            "Apps/server/gitea/api-scry/TOKEN",
            "apps/server/ds218j/api-scry/PASSWORD",
            "apps/server/k3s-prod/api-scry/TOKEN",
            "apps/server/proxmox/api-scry/TOKEN_ID",
            "apps/server/proxmox/api-scry/TOKEN_SECRET",
            "kv/scry/unifi/key",
            "latinum/github/releases",
        ]
    );
    // Englisch ebenso gültig.
    check_app_list(&AppList::from_config(&c, false).to_bytes());
}

/// Viele Instanzen mit langen Namen: höchstens 128 Einträge und 64 KB, Zwecke höchstens 200
/// Zeichen, auch wenn sich viele Instanzen einen Eintrag teilen.
#[test]
fn large_configurations_stay_within_the_limits() {
    let mut text = String::new();
    for i in 0..40 {
        // Ein gemeinsamer Eintrag (fester Pfad) für viele Instanzen mit langen deutschen Namen.
        text.push_str(&format!(
            "[[integrations.komodo]]\nname = \"Komodo-Instanz-mit-sehr-langem-Namen-Nummer-{i:03}\"\nurl = \"https://ko{i}.example.internal\"\n\n"
        ));
    }
    for i in 0..20 {
        text.push_str(&format!(
            "[[integrations.kubernetes]]\nname = \"{}{i:03}\"\nurl = \"https://k{i}.example.internal\"\n\n",
            "k".repeat(60)
        ));
    }
    let c = config(&text);
    for german in [true, false] {
        let bytes = AppList::from_config(&c, german).to_bytes();
        let targets = check_app_list(&bytes);
        assert!(targets.contains(&"latinum/github/releases".to_owned()));
    }
}

/// Nur Namen der aktuellen App-Liste lassen sich von Hand speichern; Benutzer `latinum`,
/// der Wert erscheint nie in den Zeilen.
#[test]
fn manual_store_is_limited_to_the_current_list() {
    let c = config(
        r#"
[[integrations.argocd]]
name = "argo"
url = "https://argocd.example.internal"

[[integrations.argocd]]
name = "aus"
enabled = false
url = "https://argocd2.example.internal"
token = "vault:apps/server/argocd-aus/api-scry#TOKEN"

[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "credman:scry/gitea"
"#,
    );
    let store = MemoryStore::new();
    for refused in [
        "apps/server/argocd-aus/api-scry/TOKEN", // abgeschaltete Integration
        "apps/server/gitea/api-scry/TOKEN",      // Feld mit eigenem credman:-Verweis
        "scry/gitea",
        "apps/server/argocd/api-scry/TOKEN/extra",
        "apps/server/argocd/api-scry",
        "latinum/github/releases2",
        "apps/server/argocd/api-scry/TOKEN\u{0}",
    ] {
        let r = app_list::store_listed(&store, &c, refused, &SecretString::new("geheim-123"));
        assert_eq!(r.unwrap(), None, "{refused:?}");
    }
    assert!(store.list("").unwrap().is_empty(), "nichts geschrieben");
    let stored = app_list::store_listed(
        &store,
        &c,
        "APPS/SERVER/ARGOCD/API-SCRY/token",
        &SecretString::new("geheim-123"),
    )
    .unwrap();
    assert_eq!(stored.as_deref(), Some("apps/server/argocd/api-scry/TOKEN"));
    let info = store.list("apps/").unwrap();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].user_name.as_deref(), Some("latinum"));
    let rows = app_list::rows(&store, &c, true).unwrap();
    let json = serde_json::to_string(&rows).unwrap();
    assert!(!json.contains("geheim-123"), "{json}");
    assert!(
        rows.iter()
            .any(|r| r.target == "apps/server/argocd/api-scry/TOKEN" && r.present)
    );
    assert!(
        rows.iter()
            .any(|r| r.target == "latinum/github/releases" && !r.present)
    );
}

/// Fehlerfälle ohne `[vault]`: fehlender Eintrag (mit Quelle), kein Standard, nicht benennbarer
/// Verweis; nie ein Wert in Fehlertext oder Debug-Ausgabe.
#[tokio::test]
async fn error_cases_name_the_entry_but_never_a_value() {
    let store = Arc::new(MemoryStore::new());
    store
        .write_as(
            "apps/server/home-assistant/api-scry/TOKEN",
            &SecretString::new("ha-wert-xyz\r\n"),
            None,
            "latinum",
        )
        .unwrap();
    let s = Secrets::with_env(store, None, no_env());
    let v = s
        .resolve_field("homeassistant", "ha", "token", None)
        .await
        .unwrap();
    assert_eq!(v.expose(), "ha-wert-xyz");
    let e = s
        .resolve_field("opnsense", "fw", "api_secret", None)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "missing");
    assert!(
        e.to_string()
            .contains("apps/server/opnsense/api-scry/API_SECRET")
    );
    assert!(
        e.to_string()
            .contains("apps/server/opnsense/api-scry#API_SECRET")
    );
    let e = s
        .resolve_field("synology", "mein nas", "password", None)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "no-default");
    let r: SecretRef = "vault:kv/scry/x y#token".parse().unwrap();
    let e = s
        .resolve_field("argocd", "a", "token", Some(&r))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "no-target");
    let e = s
        .resolve_field("opnsense", "fw", "api_key", None)
        .await
        .unwrap_err();
    let text = format!("{e} {e:?}");
    assert!(!text.contains("ha-wert-xyz"), "{text}");
}

/// P1v3-N1: Ist `[vault]` eingerichtet und lehnt Vault ab (z. B. weil Scrys eigene AppRole für
/// `apps/…` keine Policy hat), nennt die Meldung zuerst den fehlenden Tresor-Eintrag und
/// Castellan, dahinter den Grund von Vault. Ein gescheiterter Lesevorgang zählt nicht als
/// veralteter Lesevorgang.
#[tokio::test]
async fn vault_fehler_im_uebergang_nennt_den_fehlenden_eintrag() {
    let server = MockServer::start().await;
    Mock::given(path("/v1/apps/data/server/argocd/api-scry"))
        .respond_with(ResponseTemplate::new(403).set_body_json(serde_json::json!({
            "errors": ["permission denied"]
        })))
        .mount(&server)
        .await;
    let text = format!("[vault]\nurl = \"{}\"\ntoken = \"env:VT\"\n", server.uri());
    let vault = scry_config::load_str(&text).config.vault;
    let env: EnvLookup = Arc::new(|n| (n == "VT").then(|| "vault-token".to_owned()));
    let s = Secrets::with_env(Arc::new(MemoryStore::new()), vault.as_ref(), env);
    let r: SecretRef = "vault:apps/server/argocd/api-scry#TOKEN".parse().unwrap();
    let e = s
        .resolve_field("argocd", "argo", "token", Some(&r))
        .await
        .unwrap_err();
    println!("code={} message={e}", e.code());
    assert_eq!(e.code(), "missing");
    let message = e.to_string();
    assert!(
        message.starts_with("The entry \"apps/server/argocd/api-scry/TOKEN\" is missing"),
        "die Meldung nennt den fehlenden Tresor-Eintrag nicht zuerst: {e}"
    );
    assert!(message.contains("Castellan"), "{e}");
    assert!(message.contains("Vault denied access"), "{e}");
    assert!(!message.contains("vault-token"), "{e}");
    assert!(s.legacy_reads().is_empty(), "{:?}", s.legacy_reads());
}

/// P1v3-N3: Zwei `vault:`-Verweise, deren Ziele sich nur in Groß-/Kleinschreibung
/// unterscheiden, haben verschiedene Quellen in Vault. Das ist ein Konflikt: Die Konfiguration
/// meldet ihn an beiden Feldern (Fehler), keines der Felder steht in der App-Liste, und keine der
/// beiden Instanzen liest den Eintrag (er könnte den Wert der anderen Quelle enthalten).
#[tokio::test]
async fn kollision_der_schreibweise_gibt_keinen_fremden_wert_heraus() {
    let loaded = scry_config::load_str(
        r#"
[[integrations.argocd]]
name = "a"
url = "https://a.example.internal"
token = "vault:apps/server/team/api-scry#TOKEN"

[[integrations.argocd]]
name = "b"
url = "https://b.example.internal"
token = "vault:apps/server/Team/api-scry#TOKEN"
"#,
    );
    let reported: Vec<_> = loaded
        .diagnostics
        .iter()
        .map(|d| (d.severity, d.path.as_str(), d.code))
        .collect();
    assert_eq!(
        reported,
        [
            (
                Severity::Error,
                "integrations.argocd[0].token",
                Some("credential-entry-conflict")
            ),
            (
                Severity::Error,
                "integrations.argocd[1].token",
                Some("credential-entry-conflict")
            ),
        ]
    );
    let c = loaded.config;
    let listed: Vec<_> = standard::needed(&c, false)
        .into_iter()
        .map(|n| n.target)
        .collect();
    assert_eq!(listed, ["latinum/github/releases"]);
    let store = Arc::new(MemoryStore::new());
    store
        .write_as(
            "apps/server/team/api-scry/TOKEN",
            &SecretString::new("token-von-a"),
            None,
            "latinum",
        )
        .unwrap();
    let s = Secrets::with_env(store, None, no_env()).with_conflicts(&standard::conflicts(&c));
    for (name, entry) in [
        ("a", &c.integrations.argocd[0]),
        ("b", &c.integrations.argocd[1]),
    ] {
        let got = s
            .resolve_field("argocd", name, "token", entry.token.as_ref())
            .await;
        let e = got.expect_err("Instanz bekommt einen Wert trotz Konflikt");
        assert_eq!(e.code(), "conflict", "{name}");
        assert!(!format!("{e} {e:?}").contains("token-von-a"));
    }
    // Speichern von Hand geht für den Konfliktnamen nicht.
    let r = app_list::store_listed(
        &MemoryStore::new(),
        &c,
        "apps/server/Team/api-scry/TOKEN",
        &SecretString::new("x"),
    );
    assert_eq!(r.unwrap(), None);
}

/// P1v3-N2 (Teil): Bei mehr als 127 anderen Einträgen bleibt das Update-Token in der Liste;
/// weggelassen werden die letzten anderen Einträge in ordinaler Reihenfolge, und sie werden
/// genannt.
#[test]
fn kuerzen_behaelt_das_update_token() {
    let mut text = String::new();
    for i in 0..130 {
        text.push_str(&format!(
            "[[integrations.kubernetes]]\nname = \"k{i:03}\"\nurl = \"https://k{i}.example.internal\"\n\n"
        ));
    }
    let c = config(&text);
    let list = AppList::from_config(&c, false);
    let targets = check_app_list(&list.to_bytes());
    assert_eq!(targets.len(), 128);
    assert!(
        targets.contains(&"latinum/github/releases".to_owned()),
        "Update-Token fehlt in der gekürzten Liste"
    );
    assert_eq!(
        list.left_out(),
        [
            "apps/server/k127/api-scry/TOKEN",
            "apps/server/k128/api-scry/TOKEN",
            "apps/server/k129/api-scry/TOKEN",
        ]
    );
}

/// P1v3-N4: Glances und Traefik lesen das Passwort nur zusammen mit einem Benutzernamen; ohne
/// ihn steht der `vault:`-Verweis nicht in der Liste. (Beim Laden wird ein solcher Eintrag
/// übersprungen; eine im Code gebaute Konfiguration kann ihn haben.)
#[test]
fn passwort_ohne_benutzernamen_steht_nicht_in_der_liste() {
    let mut c = config(
        r#"
[[integrations.glances]]
name = "nas"
url = "http://nas.example.internal:61208"
username = "glances"
password = "vault:apps/server/glances/api-scry#PASSWORD"

[[integrations.traefik]]
name = "edge"
url = "https://traefik.example.internal"
username = "scry"
password = "vault:apps/server/traefik/api-scry#PASSWORD"
"#,
    );
    let all = check_app_list(&AppList::from_config(&c, false).to_bytes());
    assert_eq!(all.len(), 3, "{all:?}");
    c.integrations.glances[0].username = None;
    c.integrations.traefik[0].username = None;
    let without = check_app_list(&AppList::from_config(&c, false).to_bytes());
    assert_eq!(without, ["latinum/github/releases"]);
}

/// P1v3-N6 (hingenommen, SECURITY.md): Die von Hand schreibbaren Namen folgen der App-Liste, die
/// aus der Konfiguration entsteht. Ein `vault:`-Verweis macht seinen Namen schreibbar; geschrieben
/// wird nur ein generischer Eintrag mit Benutzer `latinum`, nie ohne den Verweis.
#[test]
fn schreibbare_namen_folgen_der_konfiguration() {
    let store = MemoryStore::new();
    let value = SecretString::new("geheim-456");
    let name = "kv/tools/shared/TOKEN";
    let without = Config::default();
    assert_eq!(
        app_list::store_listed(&store, &without, name, &value).unwrap(),
        None
    );
    let with = config(
        r#"
[[integrations.argocd]]
name = "argo"
url = "https://argocd.example.internal"
token = "vault:kv/tools/shared#TOKEN"
"#,
    );
    assert_eq!(
        app_list::store_listed(&store, &with, name, &value)
            .unwrap()
            .as_deref(),
        Some(name)
    );
    let info = store.list("kv/").unwrap();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].user_name.as_deref(), Some("latinum"));
}
