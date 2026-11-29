//! The app list of Scry (`scry.json`): the Credential Manager entries Scry reads under the shared
//! rule, for Castellan.
//!
//! Castellan reads every app list in `%LOCALAPPDATA%\Latinum\credentials` and fills the entries
//! from Vault. Scry writes its list at start and after each reload of the configuration (both
//! under the app's reload lock), only when the content changed, and atomically (a temporary file
//! with a name of its own in the same folder, then a rename, tried once more after a short pause
//! if another program holds the file). A failure is only logged; the next start or reload writes
//! again. The content comes from [`scry_config::standard::needed`].
//!
//! **Limits** (at most [`standard::MAX_ENTRIES`] entries and [`MAX_BYTES`]): the update token
//! always stays; of the other entries, the last ones in ordinal order are left out until the list
//! fits in both languages, so the same entries are left out whatever the language. What is left
//! out is logged and shown as a diagnostic ([`AppList::left_out`]). The settings page and
//! [`store_listed`] use exactly this list.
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
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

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

/// Pause before the one more attempt to replace the file. Windows refuses the rename while
/// another program (Castellan reads the list right after each change) holds the file open.
const RETRY_DELAY: Duration = Duration::from_millis(100);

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
    /// Entries left out by the limits, in ordinal order (not written).
    #[serde(skip)]
    left_out: Vec<String>,
}

impl AppList {
    /// A list of `credentials` as given.
    pub fn new(credentials: Vec<Entry>) -> Self {
        Self {
            format: FORMAT,
            app: standard::APP,
            display_name: standard::DISPLAY_NAME,
            credentials,
            left_out: Vec::new(),
        }
    }

    /// The list for `config`, within the limits (see the module documentation); `german`
    /// chooses the language of the purposes, not which entries are listed.
    pub fn from_config(config: &Config, german: bool) -> Self {
        let list = |german| {
            Self::new(
                standard::needed(config, german)
                    .into_iter()
                    .map(Entry::from)
                    .collect(),
            )
        };
        let (mut de, mut en) = (list(true), list(false));
        let left_out = fit(&mut [&mut de, &mut en]);
        let mut out = if german { de } else { en };
        out.left_out = left_out;
        out
    }

    /// The entries the limits left out of [`AppList::from_config`], in ordinal order.
    pub fn left_out(&self) -> &[String] {
        &self.left_out
    }

    /// The file content: UTF-8 JSON without BOM, within the limits (by the same rule as
    /// [`AppList::from_config`], for a list built otherwise).
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut list = self.clone();
        let left_out = fit(&mut [&mut list]);
        if !left_out.is_empty() {
            tracing::warn!(
                count = left_out.len(),
                "the app list is over its limits; the last entries are left out"
            );
        }
        list.serialized()
    }

    fn serialized(&self) -> Vec<u8> {
        let mut bytes = serde_json::to_vec_pretty(self).unwrap_or_default();
        bytes.push(b'\n');
        bytes
    }

    fn over_limits(&self) -> bool {
        self.credentials.len() > standard::MAX_ENTRIES || self.serialized().len() > MAX_BYTES
    }
}

/// The rule for the limits: while a list is over them, the last entry in ordinal order that is
/// not the update token is left out, of every list (they hold the same entries, in different
/// languages). Returns the names left out, in ordinal order.
fn fit(lists: &mut [&mut AppList]) -> Vec<String> {
    let mut left_out = Vec::new();
    while lists.iter().any(|l| l.over_limits()) {
        let Some(target) = lists.first().and_then(|l| {
            l.credentials
                .iter()
                .rev()
                .find(|e| e.target != standard::UPDATE_TOKEN_TARGET)
                .map(|e| e.target.clone())
        }) else {
            break;
        };
        for list in lists.iter_mut() {
            if let Some(i) = list.credentials.iter().rposition(|e| e.target == target) {
                list.credentials.remove(i);
            }
        }
        left_out.push(target);
    }
    left_out.reverse();
    left_out
}

/// Writes `list` as [`FILE_NAME`] in `dir` (created if needed) if the file does not already hold
/// exactly this content. Returns whether it wrote. The new content goes to a temporary file in
/// the same folder first (a name of its own for every call) and replaces the old file by a
/// rename, so a reader never sees half a file; a failed rename is tried once more after
/// [`RETRY_DELAY`].
pub fn write_if_changed(dir: &Path, list: &AppList) -> io::Result<bool> {
    write_with(dir, list, |from, to| std::fs::rename(from, to))
}

fn write_with(
    dir: &Path,
    list: &AppList,
    mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
) -> io::Result<bool> {
    let bytes = list.to_bytes();
    let file = dir.join(FILE_NAME);
    if std::fs::read(&file).is_ok_and(|old| old == bytes) {
        return Ok(false);
    }
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(temp_name());
    let written = (|| -> io::Result<()> {
        let mut f = std::fs::File::create(&temp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        if let Err(e) = rename(&temp, &file) {
            tracing::debug!(error = %e, "cannot replace the app list yet; trying once more");
            std::thread::sleep(RETRY_DELAY);
            rename(&temp, &file)?;
        }
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok(true)
}

/// A name for the temporary file that no other call uses (process id and a counter).
fn temp_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!(".{FILE_NAME}.{}.{n}.tmp", std::process::id())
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
    AppList::from_config(config, german)
        .credentials
        .into_iter()
        .map(|e| {
            let present = store
                .list(&e.target)?
                .iter()
                .any(|c| c.target.eq_ignore_ascii_case(&e.target));
            Ok(Row {
                source: format!("{}/{}#{}", e.mount, e.path, e.field),
                target: e.target,
                purpose: e.purpose,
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
    let Some(listed) = AppList::from_config(config, false)
        .credentials
        .into_iter()
        .find(|e| e.target.eq_ignore_ascii_case(target))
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
    let list = AppList::from_config(config, german);
    if !list.left_out().is_empty() {
        tracing::warn!(
            count = list.left_out().len(),
            entries = %list.left_out().join(", "),
            "the app list is over its limits; these entries are left out"
        );
    }
    match write_if_changed(dir, &list) {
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

    /// Windows refuses the rename while another program holds the file: it is tried once more.
    #[test]
    fn a_failed_rename_is_tried_once_more() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let held = || io::Error::new(io::ErrorKind::PermissionDenied, "held open");
        let first = AppList::from_config(&Config::default(), false);
        let mut calls = 0;
        let wrote = write_with(&dir, &first, |from, to| {
            calls += 1;
            if calls == 1 {
                Err(held())
            } else {
                std::fs::rename(from, to)
            }
        })
        .unwrap();
        assert!(wrote);
        assert_eq!(calls, 2);
        assert_eq!(
            std::fs::read(dir.join(FILE_NAME)).unwrap(),
            first.to_bytes()
        );
        // Refused twice: an error, the old file stays and no temporary file is left behind.
        let c = config(
            "[[integrations.argocd]]\nname = \"argo\"\nurl = \"https://argocd.example.internal\"\n",
        );
        let mut calls = 0;
        let refused = write_with(&dir, &AppList::from_config(&c, false), |_, _| {
            calls += 1;
            Err(held())
        });
        assert!(refused.is_err());
        assert_eq!(calls, 2);
        assert_eq!(
            std::fs::read(dir.join(FILE_NAME)).unwrap(),
            first.to_bytes()
        );
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [FILE_NAME]);
    }

    /// Every call writes its own temporary file, so writers at the same time (start and reload)
    /// do not take each other's.
    #[test]
    fn every_write_has_its_own_temporary_file() {
        let (a, b) = (temp_name(), temp_name());
        assert_ne!(a, b);
        assert!(a.starts_with(".scry.json.") && a.ends_with(".tmp"), "{a}");
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        std::thread::scope(|scope| {
            for i in 0..8 {
                let dir = &dir;
                scope.spawn(move || {
                    let c = config(&format!(
                        "[[integrations.argocd]]\nname = \"a{i}\"\nurl = \"https://a.example.internal\"\ntoken = \"vault:apps/server/a{i}/api-scry#TOKEN\"\n"
                    ));
                    for _ in 0..20 {
                        write_if_changed(dir, &AppList::from_config(&c, false)).unwrap();
                        write_if_changed(dir, &AppList::from_config(&Config::default(), false))
                            .unwrap();
                    }
                });
            }
        });
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, [FILE_NAME]);
    }

    /// More than 128 entries: the update token stays, the last other entries in ordinal order
    /// are left out and named; the settings page and storing by hand follow the same list.
    #[test]
    fn the_limits_keep_the_update_token_and_name_what_is_left_out() {
        let mut text = String::new();
        for i in 0..130 {
            text.push_str(&format!(
                "[[integrations.kubernetes]]\nname = \"k{i:03}\"\nurl = \"https://k{i}.example.internal\"\n\n"
            ));
        }
        let c = config(&text);
        for german in [true, false] {
            let list = AppList::from_config(&c, german);
            assert_eq!(list.credentials.len(), standard::MAX_ENTRIES);
            assert_eq!(
                list.credentials.last().map(|e| e.target.as_str()),
                Some(standard::UPDATE_TOKEN_TARGET)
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
        let store = crate::MemoryStore::new();
        assert_eq!(rows(&store, &c, true).unwrap().len(), standard::MAX_ENTRIES);
        let v = SecretString::new("v");
        assert_eq!(
            store_listed(&store, &c, "apps/server/k129/api-scry/TOKEN", &v).unwrap(),
            None
        );
        assert!(
            store_listed(&store, &c, standard::UPDATE_TOKEN_TARGET, &v)
                .unwrap()
                .is_some()
        );
    }

    /// Over 64 KB: the same entries are left out in both languages, the update token stays.
    #[test]
    fn the_size_limit_does_not_depend_on_the_language() {
        let mut text = String::new();
        for i in 0..120 {
            text.push_str(&format!(
                "[[integrations.argocd]]\nname = \"Argo-{i:03}-{}\"\nurl = \"https://a{i}.example.internal\"\ntoken = \"vault:apps/server/{i:03}{}/api-scry#TOKEN\"\n\n",
                "ä".repeat(50),
                "p".repeat(200),
            ));
        }
        let c = config(&text);
        let (de, en) = (
            AppList::from_config(&c, true),
            AppList::from_config(&c, false),
        );
        assert!(!de.left_out().is_empty());
        assert_eq!(de.left_out(), en.left_out());
        for list in [&de, &en] {
            let bytes = list.to_bytes();
            assert!(bytes.len() <= MAX_BYTES, "{}", bytes.len());
            assert_eq!(bytes, list.serialized(), "nothing more is cut");
            assert!(
                list.credentials
                    .iter()
                    .any(|e| e.target == standard::UPDATE_TOKEN_TARGET)
            );
            // Left out are the last ones in ordinal order.
            let first_left_out = &de.left_out()[0];
            assert!(
                list.credentials
                    .iter()
                    .filter(|e| e.target != standard::UPDATE_TOKEN_TARGET)
                    .all(|e| e.target < *first_left_out)
            );
        }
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
        let list = AppList::new(vec![entry; 128]);
        let bytes = list.to_bytes();
        assert!(bytes.len() <= MAX_BYTES, "{}", bytes.len());
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let n = v["credentials"].as_array().unwrap().len();
        assert!(n > 50 && n < 128, "{n}");
    }
}
