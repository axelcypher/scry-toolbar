//! The app list of Scry (`scry.json`): the Credential Manager entries Scry reads under the shared
//! rule, for Castellan.
//!
//! Castellan reads every app list in `%LOCALAPPDATA%\Latinum\credentials` and fills the entries
//! from Vault. Scry writes its list at start and after each reload of the configuration, only
//! when the content changed, and atomically (a temporary file in the same folder, then a rename).
//! A failure is only logged. The content comes from [`scry_config::standard::needed`].
//!
//! ```json
//! {
//!   "format": 1,
//!   "app": "scry",
//!   "displayName": "Scry",
//!   "credentials": [
//!     { "target": "apps/server/proxmox/api-scry/TOKEN_SECRET", "mount": "apps",
//!       "path": "server/proxmox/api-scry", "field": "TOKEN_SECRET",
//!       "purpose": "Proxmox VE „cluster“: Token-Secret" }
//!   ]
//! }
//! ```

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use scry_config::Config;
use scry_config::standard::{self, Needed};
use serde::Serialize;

use crate::credman::CredentialStore;
use crate::error::SecretError;
use crate::secret::SecretString;

/// File name of Scry's app list.
pub const FILE_NAME: &str = "scry.json";

/// Version of the file format.
pub const FORMAT: u32 = 1;

/// Largest app list in bytes.
pub const MAX_BYTES: usize = 64 * 1024;

/// One entry of the app list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub target: String,
    pub mount: String,
    pub path: String,
    pub field: String,
    pub purpose: String,
}

impl From<Needed> for Entry {
    fn from(n: Needed) -> Self {
        Self {
            target: n.target,
            mount: n.source.mount,
            path: n.source.path,
            field: n.source.field,
            purpose: n.purpose,
        }
    }
}

/// The app list as written to disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppList {
    pub format: u32,
    pub app: &'static str,
    pub display_name: &'static str,
    pub credentials: Vec<Entry>,
}

impl AppList {
    /// The list for `config`; `german` chooses the language of the purposes.
    pub fn from_config(config: &Config, german: bool) -> Self {
        Self {
            format: FORMAT,
            app: standard::APP,
            display_name: standard::DISPLAY_NAME,
            credentials: standard::needed(config, german)
                .into_iter()
                .map(Entry::from)
                .collect(),
        }
    }

    /// The file content: UTF-8 JSON without BOM, at most [`MAX_BYTES`] (entries at the end are
    /// left out, with a warning, until it fits).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut list = self.clone();
        loop {
            let mut bytes = serde_json::to_vec_pretty(&list).unwrap_or_default();
            bytes.push(b'\n');
            if bytes.len() <= MAX_BYTES || list.credentials.is_empty() {
                return bytes;
            }
            tracing::warn!(
                entries = list.credentials.len(),
                "the app list is larger than 64 KB; the last entry is left out"
            );
            list.credentials.pop();
        }
    }
}

/// Writes `list` as [`FILE_NAME`] in `dir` (created if needed) if the file does not already hold
/// exactly this content. Returns whether it wrote. The new content goes to a temporary file in
/// the same folder first and replaces the old file by a rename, so a reader never sees half a
/// file.
pub fn write_if_changed(dir: &Path, list: &AppList) -> io::Result<bool> {
    let bytes = list.to_bytes();
    let file = dir.join(FILE_NAME);
    if std::fs::read(&file).is_ok_and(|old| old == bytes) {
        return Ok(false);
    }
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".{FILE_NAME}.{}.tmp", std::process::id()));
    let written = (|| -> io::Result<()> {
        let mut f = std::fs::File::create(&temp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&temp, &file)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok(true)
}

/// A row of the settings page "Credentials": an entry of the app list and whether it exists.
/// Never a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub target: String,
    /// The Vault source as `<mount>/<path>#<field>`.
    pub source: String,
    pub purpose: String,
    /// The Credential Manager has an entry of this name.
    pub present: bool,
}

/// The entries of the current app list with their state, for the settings page. Only names are
/// listed in the store; no value is read.
pub fn rows(
    store: &dyn CredentialStore,
    config: &Config,
    german: bool,
) -> Result<Vec<Row>, SecretError> {
    standard::needed(config, german)
        .into_iter()
        .map(|n| {
            let present = store
                .list(&n.target)?
                .iter()
                .any(|c| c.target.eq_ignore_ascii_case(&n.target));
            Ok(Row {
                source: n.source.display(),
                target: n.target,
                purpose: n.purpose,
                present,
            })
        })
        .collect()
}

/// Stores a value typed by hand under an entry of the current app list (user name
/// [`standard::CREDMAN_USER`], UTF-16LE). Returns the entry name as listed, or `None` if
/// `target` is not in the list; nothing is written then.
pub fn store_listed(
    store: &dyn CredentialStore,
    config: &Config,
    target: &str,
    value: &SecretString,
) -> Result<Option<String>, SecretError> {
    let target = target.trim();
    let Some(listed) = standard::needed(config, false)
        .into_iter()
        .find(|n| n.target.eq_ignore_ascii_case(target))
    else {
        return Ok(None);
    };
    store.write_as(
        &listed.target,
        value,
        Some("Latinum (Scry)"),
        standard::CREDMAN_USER,
    )?;
    Ok(Some(listed.target))
}

/// [`write_if_changed`] for the app: logs instead of failing.
pub fn publish(dir: Option<&PathBuf>, config: &Config, german: bool) {
    let Some(dir) = dir else {
        tracing::debug!("no folder for the app list");
        return;
    };
    match write_if_changed(dir, &AppList::from_config(config, german)) {
        Ok(true) => tracing::info!(dir = %dir.display(), "app list of the credentials written"),
        Ok(false) => {}
        Err(e) => {
            tracing::warn!(error = %e, dir = %dir.display(), "cannot write the app list of the credentials");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        let l = scry_config::load_str(text);
        assert!(l.diagnostics.is_empty(), "{:#?}", l.diagnostics);
        l.config
    }

    #[test]
    fn content_follows_the_format() {
        let c = config(
            "[[integrations.proxmox]]\nname = \"cluster\"\nurl = \"https://pve.example.internal:8006\"\ntoken_id = \"scry@pve!x\"\n",
        );
        let list = AppList::from_config(&c, true);
        let v: serde_json::Value = serde_json::from_slice(&list.to_bytes()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "format": 1,
                "app": "scry",
                "displayName": "Scry",
                "credentials": [
                    {
                        "target": "apps/server/proxmox/api-scry/TOKEN_SECRET",
                        "mount": "apps",
                        "path": "server/proxmox/api-scry",
                        "field": "TOKEN_SECRET",
                        "purpose": "Proxmox VE „cluster“: Token-Secret"
                    },
                    {
                        "target": "latinum/github/releases",
                        "mount": "apps",
                        "path": "extern/github/latinum-releases-read",
                        "field": "TOKEN",
                        "purpose": "Update-Token (GitHub-Releases)"
                    }
                ]
            })
        );
        let bytes = list.to_bytes();
        assert!(!bytes.starts_with(&[0xEF, 0xBB, 0xBF]), "no BOM");
        assert!(std::str::from_utf8(&bytes).is_ok());
    }

    #[test]
    fn written_only_when_the_content_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Latinum").join("credentials");
        let empty = AppList::from_config(&Config::default(), false);
        assert!(
            write_if_changed(&dir, &empty).unwrap(),
            "folder created, file written"
        );
        let file = dir.join(FILE_NAME);
        let first = std::fs::metadata(&file).unwrap().modified().unwrap();
        assert!(!write_if_changed(&dir, &empty).unwrap());
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), first);
        let c = config(
            "[[integrations.argocd]]\nname = \"argo\"\nurl = \"https://argocd.example.internal\"\n",
        );
        assert!(write_if_changed(&dir, &AppList::from_config(&c, false)).unwrap());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("apps/server/argocd/api-scry/TOKEN"), "{text}");
        // No temporary file is left behind.
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [FILE_NAME]);
        // Back to nothing: the file stays, with only the update token.
        assert!(write_if_changed(&dir, &empty).unwrap());
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["credentials"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_failed_write_leaves_the_old_file() {
        let tmp = tempfile::tempdir().unwrap();
        // The "folder" is a file: nothing can be written into it.
        let blocked = tmp.path().join("blocked");
        std::fs::write(&blocked, b"x").unwrap();
        let list = AppList::from_config(&Config::default(), false);
        assert!(write_if_changed(&blocked, &list).is_err());
        assert_eq!(std::fs::read(&blocked).unwrap(), b"x");
        // `publish` only logs.
        publish(Some(&blocked), &Config::default(), false);
        publish(None, &Config::default(), false);
    }

    #[test]
    fn rows_show_the_state_and_only_listed_entries_can_be_stored() {
        let c = config(
            "[[integrations.unifi]]\nname = \"net\"\nurl = \"https://unifi.example.internal\"\n",
        );
        let store = crate::MemoryStore::new();
        store
            .write("latinum/github/releases", &SecretString::new("tok"), None)
            .unwrap();
        let r = rows(&store, &c, false).unwrap();
        assert_eq!(
            r,
            [
                Row {
                    target: "apps/server/unifi-network/api-scry/API_KEY".into(),
                    source: "apps/server/unifi-network/api-scry#API_KEY".into(),
                    purpose: "UniFi Network \"net\": API key".into(),
                    present: false,
                },
                Row {
                    target: "latinum/github/releases".into(),
                    source: "apps/extern/github/latinum-releases-read#TOKEN".into(),
                    purpose: "Update token (GitHub releases)".into(),
                    present: true,
                },
            ]
        );
        // A row never carries a value.
        assert!(!serde_json::to_string(&r).unwrap().contains("tok\""));
        let stored = store_listed(
            &store,
            &c,
            " APPS/server/unifi-network/api-scry/api_key ",
            &SecretString::new("k"),
        )
        .unwrap();
        assert_eq!(
            stored.as_deref(),
            Some("apps/server/unifi-network/api-scry/API_KEY")
        );
        let info = store.list("apps/").unwrap();
        assert_eq!(info[0].user_name.as_deref(), Some("latinum"));
        assert!(rows(&store, &c, false).unwrap()[0].present);
        // Anything else is refused and not written.
        for other in [
            "apps/server/other/api-scry/TOKEN",
            "scry/x",
            "",
            "git:https://github.com",
        ] {
            assert_eq!(
                store_listed(&store, &c, other, &SecretString::new("v")).unwrap(),
                None,
                "{other:?}"
            );
        }
        assert_eq!(store.list("").unwrap().len(), 2);
    }

    #[test]
    fn the_list_is_clipped_to_64_kb() {
        let entry = Entry {
            target: "t".repeat(256),
            mount: "apps".into(),
            path: "p".repeat(200),
            field: "F".into(),
            purpose: "x".repeat(200),
        };
        let list = AppList {
            format: FORMAT,
            app: "scry",
            display_name: "Scry",
            credentials: vec![entry; 128],
        };
        let bytes = list.to_bytes();
        assert!(bytes.len() <= MAX_BYTES, "{}", bytes.len());
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let n = v["credentials"].as_array().unwrap().len();
        assert!(n > 50 && n < 128, "{n}");
    }
}
