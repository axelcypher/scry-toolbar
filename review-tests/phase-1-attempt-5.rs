//! Reviewer-Tests Phase 1 (Nachtrag „Zugangsdaten aus Standardpfaden“), Versuch 5. Geprüfter
//! Stand: c038503 (GitHub-Standard unter extern/github, credman:-Namen nach der Regel,
//! Abgleichstest).
//!
//! Gehört als Integrationstest in die Crate `scry-secrets` (z. B.
//! `crates/secrets/tests/review_phase1_v5.rs`). Kein echtes Vault, kein echter Tresor: der
//! Tresor als `MemoryStore` (ohne Groß-/Kleinschreibung wie Windows).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use scry_config::standard;
use scry_config::{Config, SecretRef, Severity};
use scry_secrets::app_list::{self, AppList};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};

fn load(text: &str) -> scry_config::Loaded {
    scry_config::load_str(text)
}

fn config(text: &str) -> Config {
    let l = load(text);
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    l.config
}

fn r(s: &str) -> SecretRef {
    s.parse().unwrap()
}

fn listed(c: &Config) -> Vec<String> {
    AppList::from_config(c, true)
        .credentials
        .into_iter()
        .map(|e| e.target)
        .collect()
}

/// P1v5-N1: Der Platzhalter zeigt die Vault-Quelle mit `#`. Als `credman:` abgetippt folgt der
/// Name nicht der Regel: keine Diagnose, nicht in der App-Liste, gelesen wird ein Eintrag mit
/// `#`, den Castellan nie anlegt.
#[tokio::test]
async fn gezeigter_standard_als_credman_name_faellt_aus_der_liste() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/server/gitea/api-scry#TOKEN\"\n",
    );
    assert!(
        !listed(&c)
            .iter()
            .any(|t| t.starts_with("apps/server/gitea"))
    );
    let store = Arc::new(MemoryStore::new());
    store
        .write(
            "apps/server/gitea/api-scry/TOKEN",
            &SecretString::new("von-castellan"),
            None,
        )
        .unwrap();
    let s = Secrets::for_config(store, &c);
    let e = s
        .resolve_field(
            "gitea",
            "git",
            "token",
            Some(&r("credman:apps/server/gitea/api-scry#TOKEN")),
        )
        .await
        .unwrap_err();
    // Der von Castellan gefüllte Eintrag wird nicht gelesen.
    assert_eq!(e.code(), "not-found");
    assert!(!e.to_string().contains("von-castellan"));
}

/// Ein credman:-Name nach der Regel lässt sich auf der Seite „Zugangsdaten“ speichern (er steht
/// in der Liste), ein Name außerhalb der Regel nicht.
#[test]
fn credman_nach_der_regel_ist_auf_der_seite_speicherbar() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/server/team/api-scry/TOKEN\"\n\
         [[integrations.authentik]]\nname = \"auth\"\nurl = \"https://auth.example.internal\"\n\
         token = \"credman:scry/authentik\"\n",
    );
    let store = MemoryStore::new();
    let v = SecretString::new("wert");
    assert_eq!(
        app_list::store_listed(&store, &c, "APPS/server/team/api-scry/token", &v).unwrap(),
        Some("apps/server/team/api-scry/TOKEN".to_owned())
    );
    assert_eq!(
        app_list::store_listed(&store, &c, "scry/authentik", &v).unwrap(),
        None
    );
}

/// Der Standard-Eintrag als Name in einer zweiten Instanz und das leere Feld der ersten sind ein
/// Eintrag mit beiden Zwecken, kein Konflikt; in anderer Schreibweise ein Konflikt, keiner liest.
#[tokio::test]
async fn standard_als_name_und_leeres_feld_sind_ein_eintrag() {
    let c = config(
        "[[integrations.github]]\nname = \"a\"\n\
         [[integrations.github]]\nname = \"b\"\n\
         token = \"credman:apps/extern/github/scry-repos-read/TOKEN\"\n",
    );
    let list = AppList::from_config(&c, true);
    let gh: Vec<_> = list
        .credentials
        .iter()
        .filter(|e| {
            e.target
                .eq_ignore_ascii_case("apps/extern/github/scry-repos-read/TOKEN")
        })
        .collect();
    assert_eq!(gh.len(), 1);
    assert!(gh[0].purpose.contains("„a“") && gh[0].purpose.contains("„b“"));

    let l = load(
        "[[integrations.github]]\nname = \"a\"\n\
         [[integrations.github]]\nname = \"b\"\n\
         token = \"credman:apps/extern/github/Scry-repos-read/TOKEN\"\n",
    );
    let errors: Vec<_> = l
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert!(
        !listed(&l.config)
            .iter()
            .any(|t| t.eq_ignore_ascii_case("apps/extern/github/scry-repos-read/TOKEN"))
    );
    let store = Arc::new(MemoryStore::new());
    store
        .write(
            "apps/extern/github/scry-repos-read/TOKEN",
            &SecretString::new("geheim"),
            None,
        )
        .unwrap();
    let s = Secrets::for_config(store, &l.config);
    for (name, reference) in [
        ("a", None),
        (
            "b",
            Some(r("credman:apps/extern/github/Scry-repos-read/TOKEN")),
        ),
    ] {
        let e = s
            .resolve_field("github", name, "token", reference.as_ref())
            .await
            .unwrap_err();
        assert_eq!(e.code(), "conflict");
        assert!(!e.to_string().contains("geheim"));
        assert!(!format!("{e:?}").contains("geheim"));
    }
}

/// Die Quelle des Update-Tokens als Name nach der Regel ist ein eigener Eintrag und kein
/// Konflikt (wie der gleichlautende `vault:`-Verweis); `credman:latinum/github/releases` bleibt
/// ein Name von Hand (nicht gelistet außer als Update-Token, kein Konflikt).
#[test]
fn quelle_des_update_tokens_als_credman_name() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/extern/github/latinum-releases-read/TOKEN\"\n\
         [[integrations.authentik]]\nname = \"auth\"\nurl = \"https://auth.example.internal\"\n\
         token = \"credman:latinum/github/releases\"\n",
    );
    assert!(standard::conflicts(&c).is_empty());
    let t = listed(&c);
    assert!(t.contains(&"apps/extern/github/latinum-releases-read/TOKEN".to_owned()));
    assert_eq!(
        t.iter()
            .filter(|x| x.as_str() == standard::UPDATE_TOKEN_TARGET)
            .count(),
        1
    );
}

/// Ein Name nach der Regel liest wie der Standard: Zeilenende entfernt, nur Zeilenende ist
/// „leer“ (vorher als Name von Hand: Wert mit Zeilenende).
#[tokio::test]
async fn credman_nach_der_regel_entfernt_das_zeilenende() {
    let c = config(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:apps/server/gitea/api-scry/TOKEN\"\n",
    );
    let store = Arc::new(MemoryStore::new());
    store
        .write(
            "apps/server/gitea/api-scry/TOKEN",
            &SecretString::new("tok\r\n"),
            None,
        )
        .unwrap();
    let s = Secrets::for_config(store.clone(), &c);
    let gitea = r("credman:apps/server/gitea/api-scry/TOKEN");
    assert_eq!(
        s.resolve_field("gitea", "git", "token", Some(&gitea))
            .await
            .unwrap()
            .expose(),
        "tok"
    );
    store
        .write(
            "apps/server/gitea/api-scry/TOKEN",
            &SecretString::new("\n"),
            None,
        )
        .unwrap();
    let e = s
        .resolve_field("gitea", "git", "token", Some(&gitea))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "empty");
}
