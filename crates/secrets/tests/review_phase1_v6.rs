//! Reviewer-Tests Phase 1 (Nachtrag „Zugangsdaten“), Versuch 6, übernommen aus
//! `review-tests/phase-1-attempt-6.rs`. Geprüfter Stand: eb19028. Nur Attrappen, kein Vault.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use scry_config::{SecretRef, Severity};
use scry_secrets::app_list::AppList;

/// Grenzen der Erkennung „unter apps/“: nur `apps/` und `apps#` (ohne Groß/Klein), nach dem
/// Trimmen; `apps` allein und Namen, die nur so beginnen, bleiben Namen von Hand.
#[test]
fn grenzen_von_apps() {
    for ok in [
        "credman:apps",
        "credman:apps-old/x",
        "credman:appsx#y",
        "credman:scry/apps#x",
    ] {
        assert!(ok.parse::<SecretRef>().is_ok(), "{ok}");
    }
    for bad in [
        "credman:  apps/server/gitea/api-scry#TOKEN",
        "CREDMAN:apps#TOKEN",
        "credman:aPpS/server/gitea/api-scry/TOKEN",
        "credman:apps/data/x/TOKEN",
        "credman:apps/server/gitea/api-scry/",
        "credman:apps/",
    ] {
        let e = bad.parse::<SecretRef>().unwrap_err();
        let m = e.to_string();
        assert!(
            m.contains("apps/<path>/<FIELD>") && m.contains("vault:apps/<path>#<FIELD>"),
            "{bad}: {m}"
        );
    }
}

/// Ein ungültiger Name unter apps/ überspringt den Eintrag mit Code und Wirkung; die App-Liste
/// nennt weder den Namen noch den Standard dieser Integration.
#[test]
fn ungueltiger_name_ueberspringt_den_eintrag() {
    let l = scry_config::load_str(
        "[[integrations.gitea]]\nname = \"git\"\nurl = \"https://git.example.internal\"\n\
         token = \"credman:Apps/server/gitea/api-scry/TOKEN\"\n",
    );
    let d: Vec<_> = l
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(d.len(), 1, "{d:#?}");
    assert_eq!(d[0].code, Some("secret-credman-apps"));
    assert!(d[0].effects.contains(&"entry-skipped"), "{d:#?}");
    let list = AppList::from_config(&l.config, true);
    assert!(
        list.credentials
            .iter()
            .all(|e| !e.target.to_ascii_lowercase().contains("gitea")),
        "{:#?}",
        list.credentials
    );
}
