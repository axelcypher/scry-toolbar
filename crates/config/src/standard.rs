//! Standard places of credentials (the rule shared by the Latinum apps).
//!
//! A credential field of an integration that is left empty reads its value from the Windows
//! Credential Manager, from the entry named after the integration's standard path in Vault:
//!
//! `entry = <mount>/<path>/<FIELD>`, e.g. Vault `apps/server/proxmox/api-scry#TOKEN_SECRET` →
//! entry `apps/server/proxmox/api-scry/TOKEN_SECRET`.
//!
//! A `vault:<mount>/<path>#<FIELD>` reference is read from the entry `<mount>/<path>/<FIELD>`
//! the same way. Scry does not read Vault for either: Castellan fills these entries from Vault
//! using the app list Scry writes ([`needed`]). The only exception to the rule is the update
//! token, [`UPDATE_TOKEN_TARGET`].
//!
//! The table of standard paths ([`DEFAULTS`]) is the one place to change them. The schema shows
//! the same values to the settings window (`x-standard` at each field, with `{name}` for the
//! instance name); a test keeps both equal.

use std::collections::BTreeMap;

use crate::integrations::{
    ArgoCdConfig, AuthentikConfig, DockerConfig, GiteaConfig, GithubConfig, GlancesConfig,
    HomeAssistantConfig, Integration, KomodoConfig, KubernetesConfig, OpnsenseConfig, PbsConfig,
    ProxmoxConfig, ServiceConfig, SynologyConfig, TraefikConfig, TwitchConfig, UnifiConfig,
    UptimeKumaConfig, VaultServerConfig,
};
use crate::model::Config;
use crate::secret_ref::SecretRef;

/// The Vault mount of every standard path.
pub const MOUNT: &str = "apps";

/// Name of this app in the app list (`scry.json`) and in Castellan.
pub const APP: &str = "scry";

/// Display name of this app in the app list.
pub const DISPLAY_NAME: &str = "Scry";

/// User name of the entries written under the shared rule (by Castellan or by hand).
pub const CREDMAN_USER: &str = "latinum";

/// Entry of the token for GitHub releases (updates); the one name outside the rule.
pub const UPDATE_TOKEN_TARGET: &str = "latinum/github/releases";

/// Vault source of [`UPDATE_TOKEN_TARGET`]: mount, path, field.
pub const UPDATE_TOKEN_SOURCE: (&str, &str, &str) =
    ("apps", "extern/github/latinum-releases-read", "TOKEN");

/// Longest entry name the Credential Manager accepts and the app list allows.
pub const MAX_TARGET: usize = 256;

/// Placeholder in a standard path for the name of the instance.
pub const NAME_PLACEHOLDER: &str = "{name}";

/// The standard path of an integration type and its fields.
#[derive(Debug, Clone, Copy)]
pub struct KindDefaults {
    /// Type key in the configuration (`proxmox`).
    pub kind: &'static str,
    /// Display name of the system, for the app list ("Proxmox VE").
    pub label: &'static str,
    /// Path below [`MOUNT`]; `{name}` stands for the instance name.
    pub path: &'static str,
    /// Configuration field → field in Vault.
    pub fields: &'static [(&'static str, &'static str)],
}

/// Standard paths of Scry (mount [`MOUNT`]). Types not listed have no standard.
pub const DEFAULTS: &[KindDefaults] = &[
    KindDefaults {
        kind: "proxmox",
        label: "Proxmox VE",
        path: "server/proxmox/api-scry",
        fields: &[("token_id", "TOKEN_ID"), ("token_secret", "TOKEN_SECRET")],
    },
    KindDefaults {
        kind: "pbs",
        label: "Proxmox Backup Server",
        path: "server/pbs/api-scry",
        fields: &[("token_id", "TOKEN_ID"), ("token_secret", "TOKEN_SECRET")],
    },
    KindDefaults {
        kind: "komodo",
        label: "Komodo",
        path: "server/komodo/api-scry",
        fields: &[("api_key", "API_KEY"), ("api_secret", "API_SECRET")],
    },
    KindDefaults {
        kind: "kubernetes",
        label: "Kubernetes",
        path: "server/{name}/api-scry",
        fields: &[("token", "TOKEN")],
    },
    KindDefaults {
        kind: "argocd",
        label: "Argo CD",
        path: "server/argocd/api-scry",
        fields: &[("token", "TOKEN")],
    },
    KindDefaults {
        kind: "homeassistant",
        label: "Home Assistant",
        path: "server/home-assistant/api-scry",
        fields: &[("token", "TOKEN")],
    },
    KindDefaults {
        kind: "opnsense",
        label: "OPNsense",
        path: "server/opnsense/api-scry",
        fields: &[("api_key", "API_KEY"), ("api_secret", "API_SECRET")],
    },
    KindDefaults {
        kind: "unifi",
        label: "UniFi Network",
        path: "server/unifi-network/api-scry",
        fields: &[("api_key", "API_KEY")],
    },
    KindDefaults {
        kind: "synology",
        label: "Synology DSM",
        path: "server/{name}/api-scry",
        fields: &[("username", "USERNAME"), ("password", "PASSWORD")],
    },
    KindDefaults {
        kind: "authentik",
        label: "authentik",
        path: "server/authentik/api-scry",
        fields: &[("token", "TOKEN")],
    },
    KindDefaults {
        kind: "gitea",
        label: "Gitea",
        path: "server/gitea/api-scry",
        fields: &[("token", "TOKEN")],
    },
    KindDefaults {
        kind: "github",
        label: "GitHub",
        path: "windows/scry/app",
        fields: &[("token", "GITHUB_TOKEN")],
    },
];

/// The standard of a type, if it has one.
pub fn kind_defaults(kind: &str) -> Option<&'static KindDefaults> {
    DEFAULTS.iter().find(|d| d.kind == kind)
}

/// The field in Vault and the path (with `{name}`) of a configuration field, if it has a
/// standard.
pub fn field_default(kind: &str, field: &str) -> Option<(&'static str, &'static str)> {
    let d = kind_defaults(kind)?;
    d.fields
        .iter()
        .find(|(f, _)| *f == field)
        .map(|(_, vault)| (d.path, *vault))
}

/// The `x-standard` value of the schema for a field: `<mount>/<path>#<FIELD>` with `{name}`.
pub fn schema_value(kind: &str, field: &str) -> Option<String> {
    field_default(kind, field).map(|(path, vault)| format!("{MOUNT}/{path}#{vault}"))
}

/// A field of a KV v2 secret in Vault that the shared rule can name in the Credential Manager.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VaultSource {
    pub mount: String,
    pub path: String,
    pub field: String,
}

fn segment_ok(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

impl VaultSource {
    /// The source if it follows the rules of the app list: `mount` one segment, `path` 1–8
    /// segments (not starting with `data/`), `field` 1–64 characters, each of
    /// `[A-Za-z0-9_.-]` without `.`/`..`, and the entry name at most [`MAX_TARGET`] characters.
    pub fn new(mount: &str, path: &str, field: &str) -> Option<Self> {
        let segments: Vec<&str> = path.split('/').collect();
        let ok = segment_ok(mount)
            && (1..=8).contains(&segments.len())
            && segments.iter().all(|s| segment_ok(s))
            && !path.starts_with("data/")
            && field.len() <= 64
            && segment_ok(field);
        let source = Self {
            mount: mount.to_owned(),
            path: path.to_owned(),
            field: field.to_owned(),
        };
        (ok && source.target().len() <= MAX_TARGET).then_some(source)
    }

    /// The entry in the Credential Manager: `<mount>/<path>/<field>`.
    pub fn target(&self) -> String {
        format!("{}/{}/{}", self.mount, self.path, self.field)
    }

    /// The source as Vault writes it: `<mount>/<path>#<field>`.
    pub fn display(&self) -> String {
        format!("{}/{}#{}", self.mount, self.path, self.field)
    }
}

/// The standard source of a field of the instance `name`, if the type has one for the field and
/// the name can be part of a path (`.`, `..`, empty or other characters give none).
pub fn default_source(kind: &str, name: &str, field: &str) -> Option<VaultSource> {
    let (path, vault) = field_default(kind, field)?;
    if path.contains(NAME_PLACEHOLDER) && !segment_ok(name) {
        return None;
    }
    VaultSource::new(MOUNT, &path.replace(NAME_PLACEHOLDER, name), vault)
}

/// The source of a `vault:` reference, if the rule can name its entry.
pub fn vault_source(reference: &SecretRef) -> Option<VaultSource> {
    match reference {
        SecretRef::Vault { mount, path, field } => VaultSource::new(mount, path, field),
        _ => None,
    }
}

/// The value of a credential field of an integration entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldValue<'a> {
    /// A secret reference field (`token`, `password`, …); `None` when empty.
    Secret(Option<&'a SecretRef>),
    /// A plain text field with a standard (`token_id`, `username`); `None` when empty.
    Text(Option<&'a str>),
}

/// The credential fields of an integration entry, for [`needed`].
pub trait CredentialFields: Integration {
    /// Every field that holds or names a credential, with its key in the configuration.
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        Vec::new()
    }
}

impl CredentialFields for ServiceConfig {}
impl CredentialFields for DockerConfig {}
impl CredentialFields for VaultServerConfig {}
impl CredentialFields for UptimeKumaConfig {}
impl CredentialFields for TwitchConfig {}

impl CredentialFields for ProxmoxConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![
            ("token_id", FieldValue::Text(self.token_id.as_deref())),
            (
                "token_secret",
                FieldValue::Secret(self.token_secret.as_ref()),
            ),
        ]
    }
}

impl CredentialFields for PbsConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![
            ("token_id", FieldValue::Text(self.token_id.as_deref())),
            (
                "token_secret",
                FieldValue::Secret(self.token_secret.as_ref()),
            ),
        ]
    }
}

impl CredentialFields for KomodoConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![
            ("api_key", FieldValue::Secret(self.api_key.as_ref())),
            ("api_secret", FieldValue::Secret(self.api_secret.as_ref())),
        ]
    }
}

impl CredentialFields for GlancesConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        // No standard: only a `vault:` reference puts the password in the app list.
        vec![("password", FieldValue::Secret(self.password.as_ref()))]
    }
}

impl CredentialFields for KubernetesConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![("token", FieldValue::Secret(self.token.as_ref()))]
    }
}

impl CredentialFields for ArgoCdConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![("token", FieldValue::Secret(self.token.as_ref()))]
    }
}

impl CredentialFields for HomeAssistantConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![("token", FieldValue::Secret(self.token.as_ref()))]
    }
}

impl CredentialFields for OpnsenseConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![
            ("api_key", FieldValue::Secret(self.api_key.as_ref())),
            ("api_secret", FieldValue::Secret(self.api_secret.as_ref())),
        ]
    }
}

impl CredentialFields for UnifiConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![("api_key", FieldValue::Secret(self.api_key.as_ref()))]
    }
}

impl CredentialFields for SynologyConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![
            ("username", FieldValue::Text(self.username.as_deref())),
            ("password", FieldValue::Secret(self.password.as_ref())),
        ]
    }
}

impl CredentialFields for AuthentikConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![("token", FieldValue::Secret(self.token.as_ref()))]
    }
}

impl CredentialFields for TraefikConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        // No standard: only a `vault:` reference puts the password in the app list.
        vec![("password", FieldValue::Secret(self.password.as_ref()))]
    }
}

impl CredentialFields for GiteaConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![("token", FieldValue::Secret(self.token.as_ref()))]
    }
}

impl CredentialFields for GithubConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        vec![("token", FieldValue::Secret(self.token.as_ref()))]
    }
}

/// A Credential Manager entry Scry reads, for the app list and the settings page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needed {
    /// Name of the entry (`apps/server/proxmox/api-scry/TOKEN_SECRET`).
    pub target: String,
    /// Where Castellan takes the value from.
    pub source: VaultSource,
    /// What it is for, never a value ("Proxmox VE „cluster“: token secret").
    pub purpose: String,
}

/// Longest `purpose` of the app list.
pub const MAX_PURPOSE: usize = 200;

/// Most entries of an app list.
pub const MAX_ENTRIES: usize = 128;

fn field_label(field: &str, german: bool) -> &str {
    let (de, en) = match field {
        "token_id" => ("Token-ID", "token ID"),
        "token_secret" => ("Token-Secret", "token secret"),
        "api_key" => ("API-Schlüssel", "API key"),
        "api_secret" => ("API-Secret", "API secret"),
        "token" => ("Token", "token"),
        "username" => ("Benutzername", "user name"),
        "password" => ("Passwort", "password"),
        other => (other, other),
    };
    if german { de } else { en }
}

fn kind_label(kind: &str) -> &str {
    match kind {
        "glances" => "Glances",
        "traefik" => "Traefik",
        other => kind_defaults(other).map_or(other, |d| d.label),
    }
}

/// Cuts `text` to at most `max` characters.
fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((i, _)) => text[..i].to_owned(),
        None => text.to_owned(),
    }
}

/// The entries Scry reads from the Credential Manager under the shared rule: every empty field
/// with a standard and every `vault:` reference of the enabled integrations, and the update
/// token. Sorted by entry name in ordinal (byte) order, one entry per name (case-insensitive; several uses of one entry
/// are named together), at most [`MAX_ENTRIES`] (the rest is logged and left out).
pub fn needed(config: &Config, german: bool) -> Vec<Needed> {
    let mut by_target: BTreeMap<String, Needed> = BTreeMap::new();
    let mut add = |source: VaultSource, target: String, purpose: String| {
        let key = target.to_lowercase();
        match by_target.get_mut(&key) {
            None => {
                by_target.insert(
                    key,
                    Needed {
                        target,
                        source,
                        purpose: clip(&purpose, MAX_PURPOSE),
                    },
                );
            }
            Some(existing) if existing.source == source => {
                if !existing.purpose.split("; ").any(|p| p == purpose) {
                    existing.purpose =
                        clip(&format!("{}; {purpose}", existing.purpose), MAX_PURPOSE);
                }
            }
            Some(existing) => {
                tracing::warn!(
                    target = %existing.target,
                    kept = %existing.source.display(),
                    dropped = %source.display(),
                    "two Vault sources for one Credential Manager entry; the first is kept"
                );
            }
        }
    };
    let (mount, path, field) = UPDATE_TOKEN_SOURCE;
    if let Some(source) = VaultSource::new(mount, path, field) {
        let purpose = if german {
            "Update-Token (GitHub-Releases)"
        } else {
            "Update token (GitHub releases)"
        };
        add(source, UPDATE_TOKEN_TARGET.to_owned(), purpose.to_owned());
    }
    for (kind, name, enabled, fields) in config.integrations.all_credential_fields() {
        if !enabled {
            continue;
        }
        for (key, value) in fields {
            let source = match value {
                FieldValue::Secret(None) | FieldValue::Text(None) => {
                    default_source(kind, name, key)
                }
                FieldValue::Secret(Some(r)) => vault_source(r),
                FieldValue::Text(Some(_)) => None,
            };
            let Some(source) = source else { continue };
            let purpose = if german {
                format!(
                    "{} „{name}“: {}",
                    kind_label(kind),
                    field_label(key, german)
                )
            } else {
                format!(
                    "{} \"{name}\": {}",
                    kind_label(kind),
                    field_label(key, german)
                )
            };
            add(source.clone(), source.target(), purpose);
        }
    }
    let mut out: Vec<Needed> = by_target.into_values().collect();
    // Ordinal order (bytes, upper before lower case), as every Latinum app writes its list.
    out.sort_by(|a, b| a.target.cmp(&b.target));
    if out.len() > MAX_ENTRIES {
        tracing::warn!(
            count = out.len(),
            max = MAX_ENTRIES,
            "too many credentials for the app list; the rest is left out"
        );
        out.truncate(MAX_ENTRIES);
    }
    out
}

/// Whether Scry may write `target` under the shared rule: it is in the current app list.
pub fn is_needed(config: &Config, target: &str) -> bool {
    let t = target.trim();
    needed(config, false)
        .iter()
        .any(|n| n.target.eq_ignore_ascii_case(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_str;

    #[test]
    fn standard_sources_follow_the_rule() {
        let s = default_source("proxmox", "cluster", "token_secret").unwrap();
        assert_eq!(s.target(), "apps/server/proxmox/api-scry/TOKEN_SECRET");
        assert_eq!(s.display(), "apps/server/proxmox/api-scry#TOKEN_SECRET");
        let k = default_source("kubernetes", "k3s-prod", "token").unwrap();
        assert_eq!(k.target(), "apps/server/k3s-prod/api-scry/TOKEN");
        assert_eq!(
            default_source("github", "gh", "token").unwrap().target(),
            "apps/windows/scry/app/GITHUB_TOKEN"
        );
        // Instance names that cannot be a path segment give no standard.
        for bad in ["", ".", "..", "my nas", "a/b"] {
            assert_eq!(default_source("synology", bad, "password"), None, "{bad:?}");
        }
        // A fixed path does not depend on the name.
        assert!(default_source("argocd", "my argo", "token").is_some());
        // No standard for these.
        assert_eq!(default_source("glances", "nas", "password"), None);
        assert_eq!(default_source("traefik", "edge", "password"), None);
        assert_eq!(default_source("proxmox", "cluster", "url"), None);
    }

    #[test]
    fn vault_references_name_their_entry() {
        let r: SecretRef = "vault:apps/server/argocd/api-tessera#TOKEN"
            .parse()
            .unwrap();
        assert_eq!(
            vault_source(&r).unwrap().target(),
            "apps/server/argocd/api-tessera/TOKEN"
        );
        let api: SecretRef = "vault:kv/data/scry/px#secret".parse().unwrap();
        assert_eq!(vault_source(&api).unwrap().target(), "kv/scry/px/secret");
        for bad in [
            "vault:kv/a b#c",
            "vault:kv/x#fi eld",
            "vault:kv/1/2/3/4/5/6/7/8/9#f",
            "credman:scry/x",
            "env:X",
        ] {
            let r: SecretRef = bad.parse().unwrap();
            assert_eq!(vault_source(&r), None, "{bad}");
        }
        // "kv/" + path + "/f": 256 characters are allowed, 257 are not.
        let at_limit = format!("vault:kv/{}#f", "a".repeat(251));
        assert_eq!(
            vault_source(&at_limit.parse().unwrap())
                .unwrap()
                .target()
                .len(),
            256
        );
        let long = format!("vault:kv/{}#f", "a".repeat(252));
        assert_eq!(vault_source(&long.parse().unwrap()), None);
        assert_eq!(VaultSource::new("kv", "data/x", "f"), None);
        assert_eq!(VaultSource::new("kv", "x", &"f".repeat(65)), None);
        assert!(VaultSource::new("kv", "x", &"f".repeat(64)).is_some());
    }

    #[test]
    fn needed_lists_defaults_vault_references_and_the_update_token() {
        let l = load_str(
            r#"
[[integrations.proxmox]]
name = "cluster"
url = "https://pve.example.internal:8006"

[[integrations.proxmox]]
name = "lab"
url = "https://pve2.example.internal:8006"
token_id = "scry@pve!launcher"
token_secret = "credman:scry/lab"

[[integrations.kubernetes]]
name = "k3s"
url = "https://k3s.example.internal:6443"
token = "vault:kv/scry/k3s#token"

[[integrations.argocd]]
name = "argo"
enabled = false
url = "https://argocd.example.internal"

[[integrations.glances]]
name = "nas"
url = "http://nas.example.internal:61208"
username = "glances"
password = "vault:apps/server/glances/api-scry#PASSWORD"

[[integrations.github]]
name = "gh"
token = "env:GITHUB_TOKEN"
"#,
        );
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        let n = needed(&l.config, true);
        let targets: Vec<_> = n.iter().map(|e| e.target.as_str()).collect();
        assert_eq!(
            targets,
            [
                "apps/server/glances/api-scry/PASSWORD",
                "apps/server/proxmox/api-scry/TOKEN_ID",
                "apps/server/proxmox/api-scry/TOKEN_SECRET",
                "kv/scry/k3s/token",
                "latinum/github/releases",
            ]
        );
        assert_eq!(n[2].purpose, "Proxmox VE „cluster“: Token-Secret");
        assert_eq!(
            n[4].source.display(),
            "apps/extern/github/latinum-releases-read#TOKEN"
        );
        let en = needed(&l.config, false);
        assert_eq!(en[2].purpose, "Proxmox VE \"cluster\": token secret");
        assert!(is_needed(
            &l.config,
            "APPS/server/proxmox/api-scry/token_secret"
        ));
        assert!(!is_needed(&l.config, "scry/lab"));
    }

    #[test]
    fn one_entry_serves_several_instances() {
        let l = load_str(
            r#"
[[integrations.komodo]]
name = "a"
url = "https://a.example.internal"

[[integrations.komodo]]
name = "b"
url = "https://b.example.internal"
api_secret = "vault:apps/server/komodo/api-scry#API_SECRET"
"#,
        );
        let n = needed(&l.config, false);
        assert_eq!(n.len(), 3, "{n:#?}");
        assert_eq!(n[1].target, "apps/server/komodo/api-scry/API_SECRET");
        assert_eq!(
            n[1].purpose,
            "Komodo \"a\": API secret; Komodo \"b\": API secret"
        );
    }

    /// Ordinal order: upper case before lower case; names differing only in case are one entry.
    #[test]
    fn the_order_is_ordinal_and_names_are_unique_ignoring_case() {
        let l = load_str(
            r#"
[[integrations.argocd]]
name = "a"
url = "https://a.example.internal"
token = "vault:apps/server/b#TOKEN"

[[integrations.argocd]]
name = "b"
url = "https://b.example.internal"
token = "vault:Apps/server/z#TOKEN"

[[integrations.argocd]]
name = "c"
url = "https://c.example.internal"
token = "vault:apps/server/B#TOKEN"
"#,
        );
        let n = needed(&l.config, false);
        let targets: Vec<_> = n.iter().map(|e| e.target.as_str()).collect();
        assert_eq!(
            targets,
            [
                "Apps/server/z/TOKEN",
                "apps/server/b/TOKEN",
                "latinum/github/releases"
            ]
        );
    }

    #[test]
    fn an_empty_configuration_needs_only_the_update_token() {
        let n = needed(&Config::default(), false);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].target, UPDATE_TOKEN_TARGET);
    }

    #[test]
    fn purposes_are_clipped() {
        assert_eq!(clip("äöü", 2), "äö");
        assert_eq!(clip("ab", 5), "ab");
    }

    /// The schema shows the same standard paths as the table, and only for fields that are
    /// credential fields of their type.
    #[test]
    fn schema_extension_matches_the_table() {
        let schema = crate::json_schema();
        let defs = &schema["$defs"];
        let kinds = schema["$defs"]["Integrations"]["properties"]
            .as_object()
            .unwrap();
        let mut seen = Vec::new();
        for (kind, node) in kinds {
            let def = node["items"]["$ref"]
                .as_str()
                .unwrap()
                .trim_start_matches("#/$defs/");
            for (key, prop) in defs[def]["properties"].as_object().unwrap() {
                let expected = schema_value(kind, key);
                let actual = prop.get("x-standard").and_then(|v| v.as_str());
                assert_eq!(actual, expected.as_deref(), "{kind}.{key}");
                if actual.is_some() {
                    seen.push(format!("{kind}.{key}"));
                }
            }
        }
        let table: usize = DEFAULTS.iter().map(|d| d.fields.len()).sum();
        assert_eq!(seen.len(), table, "{seen:?}");
    }
}
