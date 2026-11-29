//! Abgleich von Lesen und App-Liste (gemeinsame Regel der Latinum-Apps, verbindlich seit
//! 29.11.2026): Jeder Eintrag, den eine Integration unter der Regel aus dem Windows-Tresor liest,
//! steht in der App-Liste (`scry.json`), mit demselben Tresor-Namen und derselben Vault-Quelle.
//! Sonst füllt Castellan ihn nie, und die Integration meldet dauerhaft „fehlt“.
//!
//! Der Test geht über den lesenden Code, nicht über die Standardtabelle allein:
//! - Die Integrationen lesen ihre Zugangsfelder mit `Ctx::credential` bzw.
//!   `Ctx::credential_text` (→ `Secrets::resolve_field`). Welche Felder sie dabei nennen, liest
//!   [`readers_name_exactly_the_listed_fields`] aus ihrem Quelltext.
//! - Welchen Eintrag `Secrets::resolve_field` dann anfragt, zeichnet ein Tresor auf, der nichts
//!   enthält ([`Recorder`]); die Meldung „fehlt“ nennt die Vault-Quelle, aus der Castellan ihn
//!   füllen soll. Beides muss zur App-Liste passen.
//!
//! Je Feld drei Formen: leer (Standard), `vault:`-Verweis und `credman:`-Name nach der
//! Namensregel. Ausgenommen und hier ausdrücklich geprüft: von Hand gepflegte `credman:`-Namen
//! außerhalb der Regel und `env:` (beide nie in der Liste). Das Update-Token prüft
//! `scry-update` (`token.rs`), die Vault-Anmeldung (`[vault]`) kann Castellan nicht füllen.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use scry_config::integrations::Integrations;
use scry_config::standard::{self, DEFAULTS, FieldValue};
use scry_config::{Config, SecretRef, Severity};
use scry_secrets::app_list::AppList;
use scry_secrets::{CredentialInfo, CredentialStore, SecretError, SecretString, Secrets};

/// Name of every test instance: a valid path segment, so types with `{name}` have a standard.
const NAME: &str = "k3s";

/// Types without a standard whose password is read only as a reference, with a user name.
const REFERENCE_ONLY: &[(&str, &str)] = &[("glances", "password"), ("traefik", "password")];

/// Types without any credential field of the shared rule, with what an instance needs besides
/// a name and an address.
const WITHOUT_CREDENTIALS: &[(&str, &str)] = &[
    ("services", ""),
    ("docker", ""),
    ("vault", ""),
    ("uptime_kuma", "status_pages = [\"home\"]\n"),
];

/// A Credential Manager that holds nothing and records every name asked for.
#[derive(Debug, Default)]
struct Recorder {
    reads: Mutex<Vec<String>>,
}

impl CredentialStore for Recorder {
    fn read(&self, target: &str) -> Result<Option<SecretString>, SecretError> {
        self.reads.lock().unwrap().push(target.to_owned());
        Ok(None)
    }

    fn write_as(
        &self,
        _target: &str,
        _secret: &SecretString,
        _comment: Option<&str>,
        _user: &str,
    ) -> Result<(), SecretError> {
        Ok(())
    }

    fn delete(&self, _target: &str) -> Result<bool, SecretError> {
        Ok(false)
    }

    fn list(&self, _prefix: &str) -> Result<Vec<CredentialInfo>, SecretError> {
        Ok(Vec::new())
    }
}

/// One instance of `kind` with the extra lines `extra`.
fn instance(kind: &str, extra: &str) -> Config {
    // Twitch has no address of its own.
    let url = if kind == "twitch" {
        String::new()
    } else {
        format!("url = \"https://{kind}.example.internal\"\n")
    };
    let text = format!("[[integrations.{kind}]]\nname = \"{NAME}\"\n{url}{extra}");
    let l = scry_config::load_str(&text);
    let errors: Vec<_> = l
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{kind}: {errors:#?}");
    l.config
}

/// The value of the credential field `field` of the only instance of `config`.
fn field_value<'a>(config: &'a Config, field: &str) -> FieldValue<'a> {
    let all = config.integrations.all_credential_fields();
    let [(_, _, _, _, fields)] = all.as_slice() else {
        panic!("expected one instance, got {}", all.len());
    };
    fields
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, v)| *v)
        .unwrap_or_else(|| panic!("no credential field {field}"))
}

/// What reading `field` of the only instance asks the Credential Manager for, and the error.
async fn read(config: &Config, kind: &str, field: &str) -> (Vec<String>, Option<SecretError>) {
    let reference: Option<&SecretRef> = match field_value(config, field) {
        FieldValue::Secret(r) => r,
        FieldValue::Text(Some(_)) => return (Vec::new(), None),
        FieldValue::Text(None) => None,
    };
    let store = Arc::new(Recorder::default());
    let secrets = Secrets::for_config(store.clone(), config);
    let result = secrets.resolve_field(kind, NAME, field, reference).await;
    let reads = store.reads.lock().unwrap().clone();
    (reads, result.err())
}

/// The entry is in the app list of `config` with the Vault source the reader names; returns
/// the source as `<mount>/<path>#<field>`.
async fn assert_listed(config: &Config, kind: &str, field: &str, case: &str) -> String {
    let (reads, error) = read(config, kind, field).await;
    let [target] = reads.as_slice() else {
        panic!("{kind}.{field} ({case}): expected one read, got {reads:?}");
    };
    let mut shown = String::new();
    for german in [true, false] {
        let list = AppList::from_config(config, german);
        let entry = list
            .credentials
            .iter()
            .find(|e| &e.target == target)
            .unwrap_or_else(|| {
                panic!("{kind}.{field} ({case}): {target} is read but not in the app list")
            });
        assert_eq!(
            entry.target,
            format!("{}/{}/{}", entry.mount, entry.path, entry.field),
            "{kind}.{field} ({case}): the entry does not follow the naming rule"
        );
        let source = format!("{}/{}#{}", entry.mount, entry.path, entry.field);
        // The message of the reader names the source Castellan fills the entry from.
        let message = error.as_ref().map(ToString::to_string).unwrap_or_default();
        assert!(
            message.contains(&format!("({source})")),
            "{kind}.{field} ({case}): the reader names another source than the list ({source}): {message}"
        );
        shown = source;
    }
    shown
}

/// The entry the reader asks for is not in the app list (kept by hand), or nothing is read.
async fn assert_not_listed(config: &Config, kind: &str, field: &str, case: &str) {
    let (reads, _) = read(config, kind, field).await;
    let listed: BTreeSet<String> = AppList::from_config(config, true)
        .credentials
        .into_iter()
        .map(|e| e.target.to_ascii_lowercase())
        .collect();
    for target in reads {
        assert!(
            !listed.contains(&target.to_ascii_lowercase()),
            "{kind}.{field} ({case}): {target} is kept by hand and must not be in the list"
        );
    }
}

/// Every type is covered: it has a standard, is reference-only, or has no credential fields.
#[test]
fn every_type_is_covered() {
    for kind in Integrations::KINDS {
        let covered = standard::kind_defaults(kind).is_some()
            || REFERENCE_ONLY.iter().any(|(k, _)| k == kind)
            || WITHOUT_CREDENTIALS.iter().any(|(k, _)| k == kind);
        assert!(covered, "{kind}: new type, add it to this test");
    }
    for (kind, extra) in WITHOUT_CREDENTIALS {
        let c = instance(kind, extra);
        let all = c.integrations.all_credential_fields();
        assert!(
            all.iter().all(|(_, _, _, _, fields)| fields.is_empty()),
            "{kind} has credential fields now: add it to this test"
        );
    }
}

/// Empty fields, `vault:` references and `credman:` names under the rule: the reader asks for
/// exactly one entry, and that entry is in the list with the source the reader names.
#[tokio::test]
async fn every_field_read_under_the_rule_is_in_the_app_list() {
    for d in DEFAULTS {
        for (field, vault_field) in d.fields {
            // Empty: the standard, as the settings window shows it (`x-standard`).
            let c = instance(d.kind, "");
            let source = assert_listed(&c, d.kind, field, "empty").await;
            let shown = standard::schema_value(d.kind, field)
                .unwrap()
                .replace(standard::NAME_PLACEHOLDER, NAME);
            assert_eq!(
                source, shown,
                "{}.{field}: the field shows another default",
                d.kind
            );

            let FieldValue::Text(None) = field_value(&c, field) else {
                // A secret field: also as references.
                let own = format!("server/own-{}/api-scry", d.kind);
                let c = instance(
                    d.kind,
                    &format!("{field} = \"vault:apps/{own}#{vault_field}\"\n"),
                );
                let s = assert_listed(&c, d.kind, field, "vault:").await;
                assert_eq!(s, format!("apps/{own}#{vault_field}"));

                let c = instance(
                    d.kind,
                    &format!("{field} = \"credman:apps/{own}/{vault_field}\"\n"),
                );
                let s = assert_listed(&c, d.kind, field, "credman: under the rule").await;
                assert_eq!(s, format!("apps/{own}#{vault_field}"));

                // The default entry written as a name counts as the standard.
                let target = shown.replace('#', "/");
                let c = instance(d.kind, &format!("{field} = \"credman:{target}\"\n"));
                let s = assert_listed(&c, d.kind, field, "credman: default name").await;
                assert_eq!(s, shown);

                // Exceptions: kept by hand, or not read from the Credential Manager at all.
                let c = instance(
                    d.kind,
                    &format!("{field} = \"credman:scry/{}-{field}\"\n", d.kind),
                );
                assert_not_listed(&c, d.kind, field, "credman: by hand").await;
                let c = instance(
                    d.kind,
                    &format!(
                        "{field} = \"env:SCRY_TEST_{}\"\n",
                        d.kind.to_ascii_uppercase()
                    ),
                );
                assert_not_listed(&c, d.kind, field, "env:").await;
                continue;
            };
            // A text field with a value is the value itself; nothing is read.
            let literal = if *field == "token_id" {
                "scry@pve!scry"
            } else {
                "scry"
            };
            let c = instance(d.kind, &format!("{field} = \"{literal}\"\n"));
            let (reads, _) = read(&c, d.kind, field).await;
            assert!(reads.is_empty(), "{}.{field}: {reads:?}", d.kind);
        }
    }
    for (kind, field) in REFERENCE_ONLY {
        let own = format!("server/own-{kind}/api-scry");
        let c = instance(
            kind,
            &format!("username = \"scry\"\n{field} = \"vault:apps/{own}#PASSWORD\"\n"),
        );
        assert_listed(&c, kind, field, "vault:").await;
        let c = instance(
            kind,
            &format!("username = \"scry\"\n{field} = \"credman:apps/{own}/PASSWORD\"\n"),
        );
        assert_listed(&c, kind, field, "credman: under the rule").await;
        let c = instance(
            kind,
            &format!("username = \"scry\"\n{field} = \"credman:scry/{kind}\"\n"),
        );
        assert_not_listed(&c, kind, field, "credman: by hand").await;
    }
}

/// The calls `.credential(&self.cfg, "<field>", …)` and `.credential_text(&self.cfg, "<field>", …)`
/// in `src/<kind>.rs` (or with `cfg` in a free function such as Twitch's `resolve_client_id`), with
/// the rest of the line.
fn reader_calls(kind: &str) -> Vec<(String, String)> {
    let file = format!("{}/src/{kind}.rs", env!("CARGO_MANIFEST_DIR"));
    let source = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut out = Vec::new();
    for marker in [
        ".credential(&self.cfg, \"",
        ".credential_text(&self.cfg, \"",
        ".credential(cfg, \"",
        ".credential_text(cfg, \"",
    ] {
        for (i, _) in source.match_indices(marker) {
            let rest = &source[i + marker.len()..];
            let (field, after) = rest.split_once('"').unwrap();
            let line = after.lines().next().unwrap_or_default();
            out.push((
                field.to_owned(),
                line.trim_start_matches([',', ' ']).to_owned(),
            ));
        }
    }
    out
}

/// The value handed to the reader for `field` is that configuration field: directly
/// (`self.cfg.<field>.…`, `cfg.<field>.…`) or a local binding of it (`let own = cfg.<field>…;`
/// in `src/<kind>.rs`, as in Twitch's `resolve_client_id`).
fn reads_own_field(kind: &str, field: &str, value: &str) -> bool {
    if value.starts_with(&format!("self.cfg.{field}."))
        || value.starts_with(&format!("cfg.{field}."))
    {
        return true;
    }
    let Some((binding, _)) = value.split_once(')') else {
        return false;
    };
    if binding.is_empty()
        || !binding
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return false;
    }
    let file = format!("{}/src/{kind}.rs", env!("CARGO_MANIFEST_DIR"));
    let source: String = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("{file}: {e}"))
        .split_whitespace()
        .collect();
    source.contains(&format!("let{binding}=cfg.{field}."))
        || source.contains(&format!("let{binding}=self.cfg.{field}."))
}

/// The integrations read exactly the fields the app list knows, each from its own configuration
/// field: a field read under another name would read an entry that is not in the list.
#[test]
fn readers_name_exactly_the_listed_fields() {
    for d in DEFAULTS {
        let calls = reader_calls(d.kind);
        let known: BTreeSet<&str> = d.fields.iter().map(|(f, _)| *f).collect();
        let read: BTreeSet<&str> = calls.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            read, known,
            "{}: fields read vs. fields with a standard",
            d.kind
        );
        for (field, value) in &calls {
            assert!(
                reads_own_field(d.kind, field, value),
                "{}: {field} is read from another configuration field: {value}",
                d.kind
            );
        }
    }
    for (kind, field) in REFERENCE_ONLY {
        let calls = reader_calls(kind);
        assert!(!calls.is_empty(), "{kind}: no credential is read any more");
        for (f, value) in &calls {
            assert_eq!(f, field, "{kind}");
            assert!(value.starts_with("Some("), "{kind}: {value}");
        }
    }
}
