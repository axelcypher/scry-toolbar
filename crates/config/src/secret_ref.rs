//! References to secrets.
//!
//! Credentials never appear in the configuration file. A field that holds one contains a
//! reference instead:
//!
//! | Form | Source |
//! |---|---|
//! | `credman:<target>` | Windows Credential Manager, generic credential `<target>` (password field) |
//! | `vault:<mount>/<path>#<field>` | HashiCorp Vault KV version 2, e.g. `vault:apps/server/proxmox/api-scry#TOKEN_SECRET` |
//! | `env:<NAME>` | environment variable of the Scry process |
//!
//! For Vault, `apps/data/server/proxmox/api-scry` (the HTTP API path) is accepted as well and means the same
//! secret.

use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Where a secret is stored.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum SecretRef {
    /// Generic credential in the Windows Credential Manager.
    CredMan { target: String },
    /// Field of a KV v2 secret in HashiCorp Vault.
    Vault {
        mount: String,
        path: String,
        field: String,
    },
    /// Environment variable.
    Env { name: String },
}

// The reference itself is not secret, but keep `Debug` identical to `Display` for readable logs.
impl fmt::Debug for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SecretRef({self})")
    }
}

/// Error for an invalid secret reference.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretRefError {
    #[error(
        "this looks like a secret written directly into the configuration; store it in the \
         Windows Credential Manager (settings, page Credentials) and write \"credman:<name>\" \
         instead"
    )]
    Plaintext,
    #[error("unknown secret source {0:?}: use credman:, vault: or env:")]
    UnknownScheme(String),
    #[error("{0}")]
    Invalid(&'static str),
}

/// The messages of [`SecretRefError::Invalid`] with a code each, so the user interface can
/// explain them in its own language.
const INVALID: &[(&str, &str)] = &[
    (CREDMAN_EMPTY, "secret-credman-empty"),
    (CREDMAN_LONG, "secret-credman-long"),
    (CREDMAN_APPS, "secret-credman-apps"),
    (ENV_NAME, "secret-env-name"),
    (VAULT_NO_FIELD, "secret-vault-field"),
    (VAULT_FIELD_EMPTY, "secret-vault-field"),
    (VAULT_NO_MOUNT, "secret-vault-path"),
    (VAULT_PATH_EMPTY, "secret-vault-path"),
    (VAULT_DOTS, "secret-vault-dots"),
];
const CREDMAN_EMPTY: &str = "credman: needs a target name";
const CREDMAN_LONG: &str = "credman target must be at most 256 printable characters";
const CREDMAN_APPS: &str = "credman: a name under apps/ is an entry Castellan fills and follows the \
     rule apps/<path>/<FIELD>; for the field in Vault write vault:apps/<path>#<FIELD>, or leave \
     the field empty for its default";
const ENV_NAME: &str = "env: needs a variable name of letters, digits and underscores";
const VAULT_NO_FIELD: &str =
    "vault: needs a field after '#', e.g. vault:apps/server/example/api-scry#TOKEN";
const VAULT_FIELD_EMPTY: &str = "vault: the field after '#' is empty";
const VAULT_NO_MOUNT: &str =
    "vault: needs <mount>/<path>, e.g. vault:apps/server/example/api-scry#TOKEN";
const VAULT_PATH_EMPTY: &str = "vault: the secret path after the mount is empty";
const VAULT_DOTS: &str = "vault: '.' and '..' are not allowed in the path";

/// The code of an [`SecretRefError::Invalid`] message (`secret-env-name`, …).
pub(crate) fn invalid_code(message: &str) -> Option<&'static str> {
    INVALID
        .iter()
        .find(|(m, _)| *m == message)
        .map(|(_, code)| *code)
}

/// Prefixes that are clearly a mistyped or foreign secret source; only these are quoted back.
/// Any other text before a colon may be the start of a password ("Sommer:2024").
const SCHEME_TYPOS: &[&str] = &[
    "cred",
    "credmann",
    "credmgr",
    "credentials",
    "wincred",
    "keyring",
    "keychain",
    "vualt",
    "valut",
    "hashicorp",
    "secret",
    "secrets",
    "environment",
    "enviroment",
    "envvar",
    "var",
    "file",
    "op",
    "bitwarden",
];

impl FromStr for SecretRef {
    type Err = SecretRefError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let Some((scheme, rest)) = s.split_once(':') else {
            return Err(SecretRefError::Plaintext);
        };
        let rest = rest.trim();
        // A URL (`https://…`, `postgres://user:pw@…`) is no reference; most likely a credential
        // was pasted.
        if rest.starts_with("//") {
            return Err(SecretRefError::Plaintext);
        }
        match scheme.trim().to_ascii_lowercase().as_str() {
            "credman" => {
                if rest.is_empty() {
                    return Err(SecretRefError::Invalid(CREDMAN_EMPTY));
                }
                if rest.len() > 256 || rest.chars().any(char::is_control) {
                    return Err(SecretRefError::Invalid(CREDMAN_LONG));
                }
                // A name under `apps/` is an entry Castellan fills from Vault; it must follow the
                // rule (`apps/<path>/<FIELD>`, [`crate::standard::credman_source`]). The field's
                // Vault source as the empty field shows it (`apps/<path>#<FIELD>`) or `Apps/…`
                // would name an entry nobody fills, outside the app list.
                if under_rule_mount(rest) && crate::standard::credman_source(rest).is_none() {
                    return Err(SecretRefError::Invalid(CREDMAN_APPS));
                }
                Ok(Self::CredMan {
                    target: rest.to_owned(),
                })
            }
            "vault" => parse_vault(rest),
            "env" => {
                let valid = !rest.is_empty()
                    && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    && !rest.starts_with(|c: char| c.is_ascii_digit());
                if !valid {
                    return Err(SecretRefError::Invalid(ENV_NAME));
                }
                Ok(Self::Env {
                    name: rest.to_owned(),
                })
            }
            // `https://…` or `user:pass` are no references; anything with a URL scheme or other
            // text before the colon is most likely a pasted credential or a typo.
            other if other.is_empty() || other.contains(['/', ' ', '@']) => {
                Err(SecretRefError::Plaintext)
            }
            // Only something that looks like a scheme name is quoted back; anything else may be
            // the beginning of a pasted credential.
            other if SCHEME_TYPOS.contains(&other) => {
                Err(SecretRefError::UnknownScheme(other.to_owned()))
            }
            _ => Err(SecretRefError::Plaintext),
        }
    }
}

/// Whether a Credential Manager name starts with the mount of the rule (`apps/` or `apps#`,
/// without regard to case, as the Credential Manager compares names).
fn under_rule_mount(name: &str) -> bool {
    let mount = crate::standard::MOUNT;
    name.get(..mount.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(mount))
        && matches!(name.as_bytes().get(mount.len()), Some(b'/' | b'#'))
}

fn parse_vault(rest: &str) -> Result<SecretRef, SecretRefError> {
    let (path, field) = rest
        .rsplit_once('#')
        .ok_or(SecretRefError::Invalid(VAULT_NO_FIELD))?;
    let field = field.trim();
    if field.is_empty() {
        return Err(SecretRefError::Invalid(VAULT_FIELD_EMPTY));
    }
    let mut segments = path
        .trim()
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty());
    let mount = segments
        .next()
        .ok_or(SecretRefError::Invalid(VAULT_NO_MOUNT))?;
    let mut rest: Vec<&str> = segments.collect();
    // Accept the HTTP API form `kv/data/<path>`.
    if rest.len() > 1 && rest[0] == "data" {
        rest.remove(0);
    }
    if rest.is_empty() {
        return Err(SecretRefError::Invalid(VAULT_PATH_EMPTY));
    }
    if rest.iter().any(|s| *s == ".." || *s == ".") {
        return Err(SecretRefError::Invalid(VAULT_DOTS));
    }
    Ok(SecretRef::Vault {
        mount: mount.to_owned(),
        path: rest.join("/"),
        field: field.to_owned(),
    })
}

impl fmt::Display for SecretRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CredMan { target } => write!(f, "credman:{target}"),
            Self::Vault { mount, path, field } => write!(f, "vault:{mount}/{path}#{field}"),
            Self::Env { name } => write!(f, "env:{name}"),
        }
    }
}

impl Serialize for SecretRef {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for SecretRef {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(RefVisitor)
    }
}

/// Accepts only strings and never quotes a rejected value: a number or flag in a secret field
/// is most likely the secret itself.
struct RefVisitor;

pub(crate) const NOT_A_REFERENCE: &str =
    "expected a secret reference such as \"credman:<name>\"; the value is not repeated here";

impl<'de> serde::de::Visitor<'de> for RefVisitor {
    type Value = SecretRef;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a secret reference string")
    }

    fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<SecretRef, E> {
        v.parse().map_err(E::custom)
    }

    fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<SecretRef, E> {
        Err(E::custom(NOT_A_REFERENCE))
    }

    fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<SecretRef, E> {
        Err(E::custom(NOT_A_REFERENCE))
    }

    fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<SecretRef, E> {
        Err(E::custom(NOT_A_REFERENCE))
    }

    fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<SecretRef, E> {
        Err(E::custom(NOT_A_REFERENCE))
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, _: A) -> Result<SecretRef, A::Error> {
        Err(serde::de::Error::custom(NOT_A_REFERENCE))
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, _: A) -> Result<SecretRef, A::Error> {
        Err(serde::de::Error::custom(NOT_A_REFERENCE))
    }
}

impl JsonSchema for SecretRef {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "SecretRef".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "type": "string",
            "pattern": "^(credman|vault|env):.+$",
            "description": "Reference to a secret: \"credman:<name>\" (Windows Credential Manager), \"vault:<mount>/<path>#<field>\" (HashiCorp Vault KV v2) or \"env:<NAME>\". Never the secret itself.",
            "examples": ["credman:scry/proxmox", "vault:apps/server/proxmox/api-scry#TOKEN_SECRET", "env:SCRY_TOKEN"],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_forms() {
        assert_eq!(
            "credman:scry/proxmox".parse::<SecretRef>().unwrap(),
            SecretRef::CredMan {
                target: "scry/proxmox".into()
            }
        );
        let v = SecretRef::Vault {
            mount: "kv".into(),
            path: "scry/px".into(),
            field: "secret".into(),
        };
        assert_eq!("vault:kv/scry/px#secret".parse::<SecretRef>().unwrap(), v);
        assert_eq!(
            "vault:kv/data/scry/px#secret".parse::<SecretRef>().unwrap(),
            v
        );
        assert_eq!("vault:/kv/scry/px/#secret".parse::<SecretRef>().unwrap(), v);
        assert_eq!(
            "env:SCRY_TOKEN".parse::<SecretRef>().unwrap(),
            SecretRef::Env {
                name: "SCRY_TOKEN".into()
            }
        );
    }

    #[test]
    fn names_under_apps_follow_the_rule() {
        // Under the rule, and names that only begin like it, stay `credman:` names.
        for name in [
            "apps/server/gitea/api-scry/TOKEN",
            "apps/extern/github/Scry-repos-read/TOKEN",
            "applications/x",
            "apps-old/x#y",
            "scry/apps/x#y",
        ] {
            assert_eq!(
                format!("credman:{name}").parse::<SecretRef>(),
                Ok(SecretRef::CredMan {
                    target: name.into()
                }),
                "{name}"
            );
        }
        // The Vault source as the empty field shows it is no entry name: the message names
        // both forms that work.
        let e = "credman:apps/server/gitea/api-scry#TOKEN"
            .parse::<SecretRef>()
            .unwrap_err();
        assert_eq!(e, SecretRefError::Invalid(CREDMAN_APPS));
        assert_eq!(invalid_code(&e.to_string()), Some("secret-credman-apps"));
        assert!(e.to_string().contains("vault:apps/<path>#<FIELD>"));
    }

    #[test]
    fn a_path_named_data_alone_is_kept() {
        let r: SecretRef = "vault:kv/data#x".parse().unwrap();
        assert_eq!(
            r,
            SecretRef::Vault {
                mount: "kv".into(),
                path: "data".into(),
                field: "x".into()
            }
        );
    }

    #[test]
    fn plaintext_is_rejected() {
        for s in [
            "hunter2",
            "s3cr3t-token-value",
            "https://example.com/token",
            "user name:pw",
        ] {
            assert_eq!(
                s.parse::<SecretRef>(),
                Err(SecretRefError::Plaintext),
                "{s}"
            );
        }
    }

    #[test]
    fn invalid_forms() {
        assert!(matches!(
            "keyring:bar".parse::<SecretRef>(),
            Err(SecretRefError::UnknownScheme(_))
        ));
        // Text before a colon that is no known source may be part of a password.
        assert_eq!(
            "Sommer:2024".parse::<SecretRef>(),
            Err(SecretRefError::Plaintext)
        );
        assert_eq!(
            "foo:bar".parse::<SecretRef>(),
            Err(SecretRefError::Plaintext)
        );
        for s in [
            "credman:",
            "credman:apps/server/gitea/api-scry#TOKEN",
            "credman:Apps/server/gitea/api-scry/TOKEN",
            "credman:apps/TOKEN",
            "credman:apps#TOKEN",
            "vault:kv/x",
            "vault:kv#f",
            "vault:kv/x#",
            "vault:kv/../x#f",
            "env:",
            "env:1A",
            "env:A-B",
        ] {
            assert!(
                matches!(s.parse::<SecretRef>(), Err(SecretRefError::Invalid(_))),
                "{s}"
            );
        }
    }

    #[test]
    fn rejected_values_are_not_echoed() {
        assert_eq!(
            "ghp_abcdef123:x".parse::<SecretRef>(),
            Err(SecretRefError::Plaintext)
        );
        assert_eq!(
            "averyverylongprefix:x".parse::<SecretRef>(),
            Err(SecretRefError::Plaintext)
        );
        let l =
            crate::load_str("[vault]\nurl = \"https://v.example.internal\"\ntoken = 98765432\n");
        let msg = &l.diagnostics[0].message;
        assert!(!msg.contains("98765432"), "{msg}");
        assert!(msg.contains("not repeated"), "{msg}");
    }
    #[test]
    fn display_round_trips() {
        for s in ["credman:scry/x", "vault:kv/a/b#c", "env:X_1"] {
            assert_eq!(s.parse::<SecretRef>().unwrap().to_string(), s);
        }
    }

    #[test]
    fn invalid_references_reach_the_settings_window_with_a_code() {
        for (value, code) in [
            ("credman:", "secret-credman-empty"),
            ("env:scry/proxmox", "secret-env-name"),
            ("env:", "secret-env-name"),
            ("vault:kv/app", "secret-vault-field"),
            ("vault:kv#token", "secret-vault-path"),
            ("vault:kv/../x#token", "secret-vault-dots"),
        ] {
            let text = format!(
                "[[integrations.homeassistant]]
name = \"ha\"
url = \"https://ha.example.internal\"
token = \"{value}\"
"
            );
            let loaded = crate::load_str(&text);
            let d = loaded
                .errors()
                .next()
                .unwrap_or_else(|| panic!("{value}: no error"));
            assert_eq!(d.path, "integrations.homeassistant[0].token", "{value}");
            assert_eq!(d.code, Some(code), "{value}: {}", d.message);
        }
        // Every message of `Invalid` has its code.
        for (message, _) in INVALID {
            assert!(invalid_code(message).is_some());
        }
    }
}
