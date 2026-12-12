//! Standard places of credentials (the rule shared by the Latinum apps).
//!
//! A credential field of an integration that is left empty reads its value from the Windows
//! Credential Manager, from the entry named after the integration's standard path in Vault:
//!
//! `entry = <mount>/<path>/<FIELD>`, e.g. Vault `apps/server/proxmox/api-scry#TOKEN_SECRET` →
//! entry `apps/server/proxmox/api-scry/TOKEN_SECRET`.
//!
//! A `vault:<mount>/<path>#<FIELD>` reference is read from the entry `<mount>/<path>/<FIELD>`
//! the same way, and so is a `credman:` reference whose name follows the rule under [`MOUNT`]
//! (`credman:apps/<path>/<FIELD>`, [`credman_source`]): it counts as
//! `vault:apps/<path>#<FIELD>`. Scry does not read Vault for any of these: Castellan fills the
//! entries from Vault using the app list Scry writes ([`needed`]). Other `credman:` names are
//! kept by hand and are not in the app list. The only exception to the rule is the update
//! token, [`UPDATE_TOKEN_TARGET`].
//!
//! The table of standard paths ([`DEFAULTS`]) is the one place to change them. The schema takes
//! them from it ([`extend_schema`]: `x-standard` at each field, with `{name}` for the instance
//! name), so the settings window shows the same values.
//!
//! Entry names in the Credential Manager ignore case. Fields whose entries differ only in case
//! but come from different Vault sources, or that name the update token's entry, are a
//! [`Conflict`]: none of them is read or listed, and the configuration reports each of them.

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
        // GitHub tokens always live under `extern/github/<purpose>` with the field `TOKEN`
        // (Homelab's Vault schema). Scry uses the Latinum token the updates read too (decision
        // of 29.11.2026); for the status it needs Actions: Read besides Contents.
        path: "extern/github/latinum-releases-read",
        fields: &[("token", "TOKEN")],
    },
    KindDefaults {
        kind: "twitch",
        label: "Twitch",
        path: "windows/scry/oauth",
        fields: &[("client_id", "CLIENT_ID")],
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

/// Writes the standard path of every credential field into `schema` as `x-standard` (see
/// [`schema_value`]), at the properties of each integration type, so the paths are written only
/// in [`DEFAULTS`].
pub(crate) fn extend_schema(schema: &mut serde_json::Value) {
    let Some(defs) = schema
        .get_mut("$defs")
        .and_then(serde_json::Value::as_object_mut)
    else {
        return;
    };
    let kinds: Vec<(String, String)> = defs
        .get("Integrations")
        .and_then(|i| i.get("properties"))
        .and_then(serde_json::Value::as_object)
        .map(|kinds| {
            kinds
                .iter()
                .filter_map(|(kind, node)| {
                    let def = node.get("items")?.get("$ref")?.as_str()?;
                    Some((kind.clone(), def.trim_start_matches("#/$defs/").to_owned()))
                })
                .collect()
        })
        .unwrap_or_default();
    for (kind, def) in kinds {
        let Some(properties) = defs
            .get_mut(&def)
            .and_then(|d| d.get_mut("properties"))
            .and_then(serde_json::Value::as_object_mut)
        else {
            continue;
        };
        for (key, property) in properties.iter_mut() {
            if let (Some(value), Some(property)) =
                (schema_value(&kind, key), property.as_object_mut())
            {
                property.insert("x-standard".to_owned(), value.into());
            }
        }
    }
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

/// The source of a Credential Manager entry whose name follows the rule under [`MOUNT`]:
/// `apps/<path>/<FIELD>` (the first segment exactly [`MOUNT`], the last the field, at least three
/// segments, each valid for [`VaultSource::new`]) is the field `<FIELD>` of
/// `apps/<path>`. Any other name (`scry/proxmox`, `kv/…`, `latinum/github/releases`) has none:
/// such an entry is kept by hand.
pub fn credman_source(target: &str) -> Option<VaultSource> {
    let (rest, field) = target.rsplit_once('/')?;
    let (mount, path) = rest.split_once('/')?;
    if mount != MOUNT {
        return None;
    }
    VaultSource::new(mount, path, field).filter(|s| s.target() == target)
}

/// The source of a reference under the rule: a `vault:` reference ([`vault_source`]) or a
/// `credman:` name that follows the rule ([`credman_source`]); `env:` and other names have none.
pub fn reference_source(reference: &SecretRef) -> Option<VaultSource> {
    match reference {
        SecretRef::Vault { .. } => vault_source(reference),
        SecretRef::CredMan { target } => credman_source(target),
        SecretRef::Env { .. } => None,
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
impl CredentialFields for TwitchConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        // A blank `client_id` reads the standard entry, like a missing one.
        let own = self
            .client_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        vec![("client_id", FieldValue::Text(own))]
    }
}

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

/// The password of HTTP Basic, which has no standard and is read only together with a user name:
/// only then does a `vault:` reference put it in the app list.
fn basic_password<'a>(
    username: Option<&str>,
    password: Option<&'a SecretRef>,
) -> Vec<(&'static str, FieldValue<'a>)> {
    match username {
        Some(_) => vec![("password", FieldValue::Secret(password))],
        None => Vec::new(),
    }
}

impl CredentialFields for GlancesConfig {
    fn credential_fields(&self) -> Vec<(&'static str, FieldValue<'_>)> {
        basic_password(self.username.as_deref(), self.password.as_ref())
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
        basic_password(self.username.as_deref(), self.password.as_ref())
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
        "client_id" => ("Client-ID", "client ID"),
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

/// A field that reads a Credential Manager entry under the shared rule: the field `field` of
/// the entry `index` (position in the loaded list of its type) of type `kind`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldUse {
    pub kind: &'static str,
    pub index: usize,
    /// Name of the instance.
    pub name: String,
    pub field: &'static str,
    /// Where Castellan takes the value from; the entry is its [`VaultSource::target`].
    pub source: VaultSource,
}

/// Fields that name one Credential Manager entry (names ignore case) with different Vault
/// sources, such as `vault:apps/server/team/api-scry#TOKEN` and
/// `vault:apps/server/Team/api-scry#TOKEN`, or that name the entry of the update token. The
/// entry could hold the value of either source, so none of these fields is read and the entry is
/// not in the app list (Castellan does not write such an entry either).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// The entry as the first field names it.
    pub target: String,
    /// The fields, by integration type in the order of the types, and within a type in the order
    /// of the configuration.
    pub uses: Vec<FieldUse>,
}

impl Conflict {
    /// Whether the fields take the name of the update token's entry.
    pub fn is_update_token(&self) -> bool {
        self.target.eq_ignore_ascii_case(UPDATE_TOKEN_TARGET)
    }

    /// The different Vault sources of the fields, as `<mount>/<path>#<field>`.
    pub fn sources(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for u in &self.uses {
            let s = u.source.display();
            if !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }
}

/// Every field of the enabled integrations that reads an entry under the shared rule (empty with
/// a standard, a `vault:` reference or a `credman:` name under the rule), by entry name in lower
/// case; by type in the order of the types, within a type in configuration order.
fn uses_by_target(config: &Config) -> BTreeMap<String, Vec<FieldUse>> {
    let mut groups: BTreeMap<String, Vec<FieldUse>> = BTreeMap::new();
    for (kind, index, name, enabled, fields) in config.integrations.all_credential_fields() {
        if !enabled {
            continue;
        }
        for (field, value) in fields {
            let source = match value {
                FieldValue::Secret(None) | FieldValue::Text(None) => {
                    default_source(kind, name, field)
                }
                FieldValue::Secret(Some(r)) => reference_source(r),
                FieldValue::Text(Some(_)) => None,
            };
            let Some(source) = source else { continue };
            groups
                .entry(source.target().to_ascii_lowercase())
                .or_default()
                .push(FieldUse {
                    kind,
                    index,
                    name: name.to_owned(),
                    field,
                    source,
                });
        }
    }
    groups
}

/// Whether the fields of one entry name are a [`Conflict`].
fn is_conflict(key: &str, uses: &[FieldUse]) -> bool {
    key.eq_ignore_ascii_case(UPDATE_TOKEN_TARGET)
        || uses
            .first()
            .is_some_and(|first| uses.iter().any(|u| u.source != first.source))
}

/// The conflicts of the enabled integrations of `config`, by entry name.
pub fn conflicts(config: &Config) -> Vec<Conflict> {
    uses_by_target(config)
        .into_iter()
        .filter(|(key, uses)| is_conflict(key, uses))
        .filter_map(|(_, uses)| {
            Some(Conflict {
                target: uses.first()?.source.target(),
                uses,
            })
        })
        .collect()
}

/// What a field is for, in the app list ("Proxmox VE „cluster“: Token-Secret").
fn purpose(u: &FieldUse, german: bool) -> String {
    let kind = kind_label(u.kind);
    let field = field_label(u.field, german);
    if german {
        format!("{kind} „{}“: {field}", u.name)
    } else {
        format!("{kind} \"{}\": {field}", u.name)
    }
}

/// The entries Scry reads from the Credential Manager under the shared rule: every empty field
/// with a standard, every `vault:` reference and every `credman:` name under the rule of the
/// enabled integrations, and always the update token. Sorted by entry name in ordinal (byte) order, one entry per name ignoring case
/// (several uses of one entry are named together in `purpose`); the fields of a [`Conflict`] are
/// left out. Not limited in number or size: the app list applies its limits
/// (`scry_secrets::app_list`).
pub fn needed(config: &Config, german: bool) -> Vec<Needed> {
    let mut out = Vec::new();
    let (mount, path, field) = UPDATE_TOKEN_SOURCE;
    if let Some(source) = VaultSource::new(mount, path, field) {
        let purpose = if german {
            "Update-Token (GitHub-Releases)"
        } else {
            "Update token (GitHub releases)"
        };
        out.push(Needed {
            target: UPDATE_TOKEN_TARGET.to_owned(),
            source,
            purpose: purpose.to_owned(),
        });
    }
    for (key, uses) in uses_by_target(config) {
        if is_conflict(&key, &uses) {
            continue;
        }
        let Some(first) = uses.first() else { continue };
        let mut purposes: Vec<String> = Vec::new();
        for u in &uses {
            let p = purpose(u, german);
            if !purposes.contains(&p) {
                purposes.push(p);
            }
        }
        out.push(Needed {
            target: first.source.target(),
            source: first.source.clone(),
            purpose: clip(&purposes.join("; "), MAX_PURPOSE),
        });
    }
    // Ordinal order (bytes, upper before lower case), as every Latinum app writes its list.
    out.sort_by(|a, b| a.target.cmp(&b.target));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Severity, load_str};

    #[test]
    fn standard_sources_follow_the_rule() {
        let s = default_source("proxmox", "cluster", "token_secret").unwrap();
        assert_eq!(s.target(), "apps/server/proxmox/api-scry/TOKEN_SECRET");
        assert_eq!(s.display(), "apps/server/proxmox/api-scry#TOKEN_SECRET");
        let k = default_source("kubernetes", "k3s-prod", "token").unwrap();
        assert_eq!(k.target(), "apps/server/k3s-prod/api-scry/TOKEN");
        assert_eq!(
            default_source("github", "gh", "token").unwrap().display(),
            "apps/extern/github/latinum-releases-read#TOKEN"
        );
        assert_eq!(
            default_source("twitch", "me", "client_id")
                .unwrap()
                .target(),
            "apps/windows/scry/oauth/CLIENT_ID"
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
    fn credman_names_under_the_rule_have_a_source() {
        let gh = credman_source("apps/extern/github/latinum-releases-read/TOKEN").unwrap();
        assert_eq!(
            gh.display(),
            "apps/extern/github/latinum-releases-read#TOKEN"
        );
        assert_eq!(gh, default_source("github", "gh", "token").unwrap());
        assert_eq!(
            credman_source("apps/server/proxmox/api-scry/TOKEN_SECRET"),
            default_source("proxmox", "cluster", "token_secret")
        );
        assert_eq!(
            credman_source("apps/x/F"),
            VaultSource::new("apps", "x", "F")
        );
        for kept_by_hand in [
            "scry/github",
            "apps/TOKEN",
            "apps",
            "kv/server/x/api-scry/TOKEN",
            "Apps/server/x/api-scry/TOKEN",
            "latinum/github/releases",
            "apps/server/a b/TOKEN",
            "apps/data/x/TOKEN",
            "apps//x/TOKEN",
            "apps/x/TOKEN/",
            "apps/x/TOK#EN",
            "apps/1/2/3/4/5/6/7/8/9/F",
        ] {
            assert_eq!(credman_source(kept_by_hand), None, "{kept_by_hand}");
        }
        let r = |s: &str| -> SecretRef { s.parse().unwrap() };
        assert_eq!(
            reference_source(&r("credman:apps/server/k3s/api-scry/TOKEN")),
            VaultSource::new("apps", "server/k3s/api-scry", "TOKEN")
        );
        assert_eq!(
            reference_source(&r("vault:apps/server/k3s/api-scry#TOKEN")),
            VaultSource::new("apps", "server/k3s/api-scry", "TOKEN")
        );
        assert_eq!(reference_source(&r("credman:scry/k3s")), None);
        assert_eq!(reference_source(&r("env:K3S_TOKEN")), None);
    }

    /// A `credman:` name under the rule is one entry with a `vault:` reference to the same
    /// source; written with another case it is a conflict like two `vault:` references.
    #[test]
    fn credman_names_under_the_rule_join_and_conflict_like_vault_references() {
        let l = load_str(
            r#"
[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "credman:apps/server/team/api-scry/TOKEN"

[[integrations.kubernetes]]
name = "k3s"
url = "https://k3s.example.internal:6443"
token = "vault:apps/server/team/api-scry#TOKEN"
"#,
        );
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        assert!(conflicts(&l.config).is_empty());
        let team: Vec<_> = needed(&l.config, true)
            .into_iter()
            .filter(|n| n.target == "apps/server/team/api-scry/TOKEN")
            .collect();
        assert_eq!(team.len(), 1);
        // In the order of the types in the configuration.
        assert_eq!(
            team[0].purpose,
            "Kubernetes „k3s“: Token; Gitea „git“: Token"
        );

        let l = load_str(
            r#"
[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "credman:apps/server/team/api-scry/TOKEN"

[[integrations.kubernetes]]
name = "k3s"
url = "https://k3s.example.internal:6443"
token = "vault:apps/server/Team/api-scry#TOKEN"
"#,
        );
        assert_eq!(conflicts(&l.config).len(), 1);
        assert!(!needed(&l.config, true).iter().any(|n| {
            n.target
                .eq_ignore_ascii_case("apps/server/team/api-scry/TOKEN")
        }));
    }

    #[test]
    fn needed_lists_defaults_references_under_the_rule_and_the_update_token() {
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

[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "credman:apps/server/gitea/api-scry/TOKEN"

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
                "apps/server/gitea/api-scry/TOKEN",
                "apps/server/glances/api-scry/PASSWORD",
                "apps/server/proxmox/api-scry/TOKEN_ID",
                "apps/server/proxmox/api-scry/TOKEN_SECRET",
                "kv/scry/k3s/token",
                "latinum/github/releases",
            ]
        );
        assert_eq!(n[0].source.display(), "apps/server/gitea/api-scry#TOKEN");
        assert_eq!(n[3].purpose, "Proxmox VE „cluster“: Token-Secret");
        assert_eq!(
            n[5].source.display(),
            "apps/extern/github/latinum-releases-read#TOKEN"
        );
        let en = needed(&l.config, false);
        assert_eq!(en[3].purpose, "Proxmox VE \"cluster\": token secret");
    }

    /// Glances and Traefik read the password only together with a user name; without one, its
    /// `vault:` reference is not in the list. (Loading skips such an entry; a configuration built
    /// in code can still have one.)
    #[test]
    fn a_basic_password_is_listed_only_with_a_user_name() {
        let mut l = load_str(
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

[[integrations.traefik]]
name = "edge2"
url = "https://traefik2.example.internal"
username = "scry"
password = "vault:apps/server/traefik2/api-scry#PASSWORD"
"#,
        );
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        l.config.integrations.glances[0].username = None;
        l.config.integrations.traefik[0].username = None;
        let targets: Vec<_> = needed(&l.config, false)
            .into_iter()
            .map(|n| n.target)
            .collect();
        assert_eq!(
            targets,
            [
                "apps/server/traefik2/api-scry/PASSWORD",
                "latinum/github/releases"
            ]
        );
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

    /// Ordinal order: upper case before lower case.
    #[test]
    fn the_order_is_ordinal() {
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
        assert!(conflicts(&l.config).is_empty());
    }

    /// Entry names ignore case: the same source spelled the same way is one entry; sources that
    /// differ only in case, or a field that names the update token's entry, are a conflict that
    /// leaves every such field out of the list. The update token always stays.
    #[test]
    fn names_differing_only_in_case_are_a_conflict() {
        let l = load_str(
            r#"
[[integrations.argocd]]
name = "a"
url = "https://a.example.internal"
token = "vault:apps/server/team/api-scry#TOKEN"

[[integrations.argocd]]
name = "b"
url = "https://b.example.internal"
token = "vault:apps/server/Team/api-scry#TOKEN"

[[integrations.argocd]]
name = "c"
url = "https://c.example.internal"
token = "vault:apps/server/team/api-scry#TOKEN"

[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "vault:Latinum/github#releases"

[[integrations.kubernetes]]
name = "Gitea"
url = "https://k3s.example.internal:6443"

[[integrations.authentik]]
name = "id"
url = "https://auth.example.internal"
"#,
        );
        // Each field is reported (an error, so the settings window does not save a new one).
        let reported: Vec<_> = l
            .diagnostics
            .iter()
            .map(|d| (d.severity, d.path.as_str(), d.code.unwrap_or_default()))
            .collect();
        assert_eq!(
            reported,
            [
                (
                    Severity::Error,
                    "integrations.argocd[0].token",
                    "credential-entry-conflict"
                ),
                (
                    Severity::Error,
                    "integrations.argocd[1].token",
                    "credential-entry-conflict"
                ),
                (
                    Severity::Error,
                    "integrations.argocd[2].token",
                    "credential-entry-conflict"
                ),
                (
                    Severity::Error,
                    "integrations.gitea[0].token",
                    "credential-entry-reserved"
                ),
            ],
            "{:#?}",
            l.diagnostics
        );
        assert!(
            l.diagnostics[1]
                .message
                .contains("apps/server/team/api-scry#TOKEN, apps/server/Team/api-scry#TOKEN"),
            "{}",
            l.diagnostics[1].message
        );
        let targets: Vec<_> = needed(&l.config, false)
            .into_iter()
            .map(|n| n.target)
            .collect();
        // Kubernetes "Gitea" alone reads apps/server/Gitea/api-scry/TOKEN; the Gitea instance
        // names another entry here (its own reference), so there is no conflict between them.
        assert_eq!(
            targets,
            [
                "apps/server/Gitea/api-scry/TOKEN",
                "apps/server/authentik/api-scry/TOKEN",
                "latinum/github/releases"
            ]
        );
        let c = conflicts(&l.config);
        assert_eq!(c.len(), 2, "{c:#?}");
        assert_eq!(c[0].target, "apps/server/team/api-scry/TOKEN");
        assert!(!c[0].is_update_token());
        let who: Vec<_> = c[0].uses.iter().map(|u| (u.kind, u.index)).collect();
        assert_eq!(who, [("argocd", 0), ("argocd", 1), ("argocd", 2)]);
        assert_eq!(
            c[0].sources(),
            [
                "apps/server/team/api-scry#TOKEN",
                "apps/server/Team/api-scry#TOKEN"
            ]
        );
        assert_eq!(c[1].target, "Latinum/github/releases");
        assert!(c[1].is_update_token());
        assert_eq!(c[1].uses[0].field, "token");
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

    /// P1v3-N5: the paths are written only in the table; the model's own schema has none, the
    /// schema of [`crate::json_schema`] gets them from [`DEFAULTS`].
    #[test]
    fn the_schema_takes_the_paths_from_the_table() {
        let raw = schemars::schema_for!(Config).to_value().to_string();
        assert!(
            !raw.contains("x-standard"),
            "paths written outside the table"
        );
        let mut schema = schemars::schema_for!(Config).to_value();
        extend_schema(&mut schema);
        assert_eq!(schema, crate::json_schema());
        assert!(
            schema
                .to_string()
                .contains("apps/server/{name}/api-scry#TOKEN")
        );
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
