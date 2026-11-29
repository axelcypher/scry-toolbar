//! Well-known directories.
//!
//! | Purpose | Windows default | Override |
//! |---|---|---|
//! | configuration | `%APPDATA%\Scry` | `SCRY_CONFIG_DIR` |
//! | data (history, audit log) | `%LOCALAPPDATA%\Scry` | `SCRY_DATA_DIR` |
//! | cache (icons, indexes) | `%LOCALAPPDATA%\Scry\cache` | `SCRY_CACHE_DIR` |
//! | logs | `%LOCALAPPDATA%\Scry\logs` | `SCRY_LOG_DIR` |
//! | app lists of the credentials (shared by the Latinum apps) | `%LOCALAPPDATA%\Latinum\credentials` | `SCRY_CREDENTIALS_DIR` |
//!
//! On other platforms (development only) the XDG variables or `~/.config` and `~/.local/share`
//! are used.

use std::env;
use std::path::{Path, PathBuf};

use crate::PRODUCT;

/// Error when no base directory can be determined.
#[derive(Debug, thiserror::Error)]
#[error("cannot determine the {what} directory: set {var} or the platform default variable")]
pub struct PathError {
    what: &'static str,
    var: &'static str,
}

/// The directories Scry reads and writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub log_dir: PathBuf,
    /// Folder of the app lists Castellan reads (`scry.json`), one per user like the Credential
    /// Manager.
    pub credentials_dir: PathBuf,
}

impl Paths {
    /// Resolves the directories from the environment of the current process.
    pub fn from_env() -> Result<Self, PathError> {
        Self::resolve(|name| {
            env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        })
    }

    /// Resolves the directories with a custom variable lookup (used by tests).
    pub fn resolve(lookup: impl Fn(&str) -> Option<PathBuf>) -> Result<Self, PathError> {
        let config_dir = match lookup("SCRY_CONFIG_DIR") {
            Some(dir) => dir,
            None => platform_config_base(&lookup)
                .ok_or(PathError {
                    what: "configuration",
                    var: "SCRY_CONFIG_DIR",
                })?
                .join(PRODUCT),
        };
        let data_dir = match lookup("SCRY_DATA_DIR") {
            Some(dir) => dir,
            None => platform_data_base(&lookup)
                .ok_or(PathError {
                    what: "data",
                    var: "SCRY_DATA_DIR",
                })?
                .join(PRODUCT),
        };
        let cache_dir = lookup("SCRY_CACHE_DIR").unwrap_or_else(|| data_dir.join("cache"));
        let log_dir = lookup("SCRY_LOG_DIR").unwrap_or_else(|| data_dir.join("logs"));
        let credentials_dir = lookup("SCRY_CREDENTIALS_DIR")
            .or_else(|| {
                platform_data_base(&lookup).map(|base| base.join("Latinum").join("credentials"))
            })
            .unwrap_or_else(|| data_dir.join("credentials"));
        Ok(Self {
            config_dir,
            data_dir,
            cache_dir,
            log_dir,
            credentials_dir,
        })
    }

    /// Directories rooted in one folder, for tests and portable installations.
    pub fn portable(root: &Path) -> Self {
        Self {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            cache_dir: root.join("data").join("cache"),
            log_dir: root.join("data").join("logs"),
            credentials_dir: root.join("data").join("credentials"),
        }
    }

    /// The main configuration file.
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("scry.toml")
    }

    /// Creates every directory that does not exist yet.
    pub fn create_all(&self) -> std::io::Result<()> {
        for dir in [
            &self.config_dir,
            &self.data_dir,
            &self.cache_dir,
            &self.log_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}

#[cfg(windows)]
fn platform_config_base(lookup: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    lookup("APPDATA")
}

#[cfg(windows)]
fn platform_data_base(lookup: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    lookup("LOCALAPPDATA")
}

#[cfg(not(windows))]
fn platform_config_base(lookup: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    lookup("XDG_CONFIG_HOME").or_else(|| lookup("HOME").map(|h| h.join(".config")))
}

#[cfg(not(windows))]
fn platform_data_base(lookup: &impl Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    lookup("XDG_DATA_HOME").or_else(|| lookup("HOME").map(|h| h.join(".local").join("share")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<PathBuf> {
        let map: HashMap<String, PathBuf> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), PathBuf::from(v)))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn overrides_win() {
        let paths = Paths::resolve(lookup(&[
            ("SCRY_CONFIG_DIR", "/c"),
            ("SCRY_DATA_DIR", "/d"),
            ("SCRY_CACHE_DIR", "/k"),
            ("SCRY_LOG_DIR", "/l"),
        ]))
        .unwrap();
        assert_eq!(paths.config_dir, PathBuf::from("/c"));
        assert_eq!(paths.data_dir, PathBuf::from("/d"));
        assert_eq!(paths.cache_dir, PathBuf::from("/k"));
        assert_eq!(paths.log_dir, PathBuf::from("/l"));
        // No platform base: the app lists go next to the data.
        assert_eq!(
            paths.credentials_dir,
            PathBuf::from("/d").join("credentials")
        );
        let own = Paths::resolve(lookup(&[
            ("SCRY_CONFIG_DIR", "/c"),
            ("SCRY_DATA_DIR", "/d"),
            ("SCRY_CREDENTIALS_DIR", "/cred"),
        ]))
        .unwrap();
        assert_eq!(own.credentials_dir, PathBuf::from("/cred"));
        assert_eq!(paths.config_file(), PathBuf::from("/c").join("scry.toml"));
    }

    #[test]
    fn cache_and_logs_follow_data_dir() {
        let paths = Paths::resolve(lookup(&[
            ("SCRY_CONFIG_DIR", "/c"),
            ("SCRY_DATA_DIR", "/d"),
        ]))
        .unwrap();
        assert_eq!(paths.cache_dir, PathBuf::from("/d").join("cache"));
        assert_eq!(paths.log_dir, PathBuf::from("/d").join("logs"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_defaults() {
        let paths = Paths::resolve(lookup(&[
            ("APPDATA", r"C:\Users\u\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\u\AppData\Local"),
        ]))
        .unwrap();
        assert_eq!(
            paths.config_dir,
            PathBuf::from(r"C:\Users\u\AppData\Roaming\Scry")
        );
        assert_eq!(
            paths.data_dir,
            PathBuf::from(r"C:\Users\u\AppData\Local\Scry")
        );
        assert_eq!(
            paths.credentials_dir,
            PathBuf::from(r"C:\Users\u\AppData\Local\Latinum\credentials")
        );
    }

    #[test]
    fn missing_base_is_an_error() {
        let err = Paths::resolve(lookup(&[])).unwrap_err();
        assert!(err.to_string().contains("SCRY_CONFIG_DIR"));
    }

    #[test]
    fn portable_layout_and_creation() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::portable(tmp.path());
        paths.create_all().unwrap();
        assert!(paths.log_dir.is_dir());
        assert!(paths.cache_dir.starts_with(&paths.data_dir));
    }
}
