//! Reviewer-Tests Phase 1 (Nachtrag „GitHub-Standard ist das Latinum-Token in Vault“), Versuch 7.
//! Geprüfter Stand: 8908e2e. Gehört als Integrationstest in die Crate `scry-secrets` (ausgeführt
//! als `crates/secrets/tests/zz_review_p1v7.rs`). Kein echtes Vault, kein echter Tresor: der
//! Tresor als `MemoryStore` (ohne Groß-/Kleinschreibung wie Windows).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use scry_config::standard;
use scry_config::{Config, SecretRef, Severity};
use scry_secrets::app_list::{self, AppList};
use scry_secrets::{CredentialStore, MemoryStore, SecretString, Secrets};

const GH: &str = "apps/extern/github/latinum-releases-read/TOKEN";
const GH_SOURCE: &str = "apps/extern/github/latinum-releases-read#TOKEN";

fn config(text: &str) -> Config {
    let l = scry_config::load_str(text);
    assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
    l.config
}

fn r(s: &str) -> SecretRef {
    s.parse().unwrap()
}

fn github(extra: &str) -> Config {
    config(&format!("[[integrations.github]]\nname = \"gh\"\n{extra}"))
}

/// Leeres GitHub-Feld: zwei Einträge mit derselben Vault-Quelle (Standard nach der Regel und das
/// Update-Token unter seinem Sondernamen), kein Konflikt, ordinal sortiert, beide in der Datei.
#[test]
fn leeres_feld_und_update_token_sind_zwei_eintraege_derselben_quelle() {
    let c = github("");
    assert!(standard::conflicts(&c).is_empty());
    let list = AppList::from_config(&c, true);
    let rows: Vec<_> = list
        .credentials
        .iter()
        .map(|e| {
            (
                e.target.as_str(),
                format!("{}/{}#{}", e.mount, e.path, e.field),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (GH, GH_SOURCE.to_owned()),
            (standard::UPDATE_TOKEN_TARGET, GH_SOURCE.to_owned()),
        ]
    );
    assert!(list.left_out().is_empty());
    let json: serde_json::Value = serde_json::from_slice(&list.to_bytes()).unwrap();
    let targets: Vec<_> = json["credentials"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["target"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(targets, [GH, standard::UPDATE_TOKEN_TARGET]);
}

/// Das leere Feld liest genau den gelisteten Eintrag, nicht das Update-Token; fehlt er, nennt
/// die Meldung die Quelle der Liste.
#[tokio::test]
async fn leeres_feld_liest_den_eintrag_nach_der_regel() {
    let c = github("");
    let store = Arc::new(MemoryStore::new());
    store
        .write(
            standard::UPDATE_TOKEN_TARGET,
            &SecretString::new("update"),
            None,
        )
        .unwrap();
    let s = Secrets::for_config(store.clone(), &c);
    let e = s
        .resolve_field("github", "gh", "token", None)
        .await
        .unwrap_err();
    let m = e.to_string();
    assert!(m.contains(GH) && m.contains(&format!("({GH_SOURCE})")), "{m}");
    store
        .write(GH, &SecretString::new("regel\r\n"), None)
        .unwrap();
    assert_eq!(
        s.resolve_field("github", "gh", "token", None)
            .await
            .unwrap()
            .expose(),
        "regel"
    );
}

/// Heutige Konfiguration des Nutzers: `credman:latinum/github/releases` ist ein Name von Hand,
/// liest genau diesen Eintrag, ist kein Konflikt und steht nur einmal (als Update-Token) in der
/// Liste; der Standard-Eintrag der Integration steht dann nicht in der Liste.
#[tokio::test]
async fn credman_update_token_im_github_feld() {
    let c = github("token = \"credman:latinum/github/releases\"\n");
    assert!(standard::conflicts(&c).is_empty());
    let targets: Vec<_> = AppList::from_config(&c, true)
        .credentials
        .into_iter()
        .map(|e| e.target)
        .collect();
    assert_eq!(targets, [standard::UPDATE_TOKEN_TARGET]);
    let store = Arc::new(MemoryStore::new());
    store
        .write(standard::UPDATE_TOKEN_TARGET, &SecretString::new("u"), None)
        .unwrap();
    store.write(GH, &SecretString::new("g"), None).unwrap();
    let s = Secrets::for_config(store.clone(), &c);
    let gh = r("credman:latinum/github/releases");
    assert_eq!(
        s.resolve_field("github", "gh", "token", Some(&gh))
            .await
            .unwrap()
            .expose(),
        "u"
    );
}

/// `vault:` mit der Quelle des Standards ist der Standard-Eintrag: ein Eintrag mit beiden Zwecken
/// neben einer leeren zweiten Instanz, kein Konflikt, und er liest denselben Eintrag.
#[tokio::test]
async fn vault_verweis_auf_die_quelle_ist_der_standard() {
    let c = config(&format!(
        "[[integrations.github]]\nname = \"a\"\n\
         [[integrations.github]]\nname = \"b\"\ntoken = \"vault:{GH_SOURCE}\"\n"
    ));
    assert!(standard::conflicts(&c).is_empty());
    let list = AppList::from_config(&c, true);
    let gh: Vec<_> = list
        .credentials
        .iter()
        .filter(|e| e.target.eq_ignore_ascii_case(GH))
        .collect();
    assert_eq!(gh.len(), 1);
    assert!(gh[0].purpose.contains("„a“") && gh[0].purpose.contains("„b“"));
    assert_eq!(list.credentials.len(), 2);
    let store = Arc::new(MemoryStore::new());
    store.write(GH, &SecretString::new("v"), None).unwrap();
    let s = Secrets::for_config(store.clone(), &c);
    let v = r(&format!("vault:{GH_SOURCE}"));
    assert_eq!(
        s.resolve_field("github", "b", "token", Some(&v))
            .await
            .unwrap()
            .expose(),
        "v"
    );
}

/// Ein `vault:`-Verweis, dessen Eintrag der Sondername des Update-Tokens wäre, bleibt ein
/// Konflikt (reserviert); das Update-Token bleibt in der Liste.
#[test]
fn vault_auf_den_sondernamen_bleibt_reserviert() {
    let l = scry_config::load_str(
        "[[integrations.github]]\nname = \"gh\"\ntoken = \"vault:latinum/github#releases\"\n",
    );
    let codes: Vec<_> = l
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter_map(|d| d.code)
        .collect();
    assert_eq!(codes, ["credential-entry-reserved"]);
    let targets: Vec<_> = AppList::from_config(&l.config, true)
        .credentials
        .into_iter()
        .map(|e| e.target)
        .collect();
    assert_eq!(targets, [standard::UPDATE_TOKEN_TARGET]);
}

/// Von Hand speichern geht unter beiden Namen, solange GitHub eingeschaltet ist; ohne GitHub nur
/// unter dem Update-Token.
#[test]
fn von_hand_speichern_unter_beiden_namen() {
    let v = SecretString::new("x");
    let store = MemoryStore::new();
    let on = github("");
    assert_eq!(
        app_list::store_listed(&store, &on, GH, &v).unwrap(),
        Some(GH.to_owned())
    );
    assert_eq!(
        app_list::store_listed(&store, &on, standard::UPDATE_TOKEN_TARGET, &v).unwrap(),
        Some(standard::UPDATE_TOKEN_TARGET.to_owned())
    );
    let off = github("enabled = false\n");
    assert_eq!(app_list::store_listed(&store, &off, GH, &v).unwrap(), None);
}
