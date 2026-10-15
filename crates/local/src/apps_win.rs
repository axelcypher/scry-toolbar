//! [`AppCatalog`] for Windows: Start menu folders and the Apps folder through the shell.

use std::path::PathBuf;

use scry_win::apps::{apps_folder, shortcuts, start_menu_folders, with_com};

use crate::apps::{App, AppCatalog, ShellEntry, Shortcut, merge};

/// Reads the applications of the current user.
#[derive(Debug, Default)]
pub struct WinApps;

impl AppCatalog for WinApps {
    fn folders(&self, extra_folders: &[PathBuf]) -> Vec<PathBuf> {
        let mut folders = start_menu_folders();
        folders.extend(extra_folders.iter().cloned());
        folders
    }

    fn load(&self, extra_folders: &[PathBuf]) -> Vec<App> {
        let mut folders = start_menu_folders();
        folders.extend(extra_folders.iter().filter(|f| f.is_dir()).cloned());
        let read = with_com(move || {
            let links = shortcuts(&folders);
            let shell = apps_folder().unwrap_or_else(|e| {
                tracing::warn!(error = %e, "cannot read the Apps folder");
                Vec::new()
            });
            (links, shell)
        });
        match read {
            Ok((links, shell)) => merge(
                links
                    .into_iter()
                    .map(|s| Shortcut {
                        name: s.name,
                        file: s.file,
                        target: s.target,
                    })
                    .collect(),
                shell
                    .into_iter()
                    .map(|e| ShellEntry {
                        name: e.name,
                        id: e.id,
                    })
                    .collect(),
            ),
            Err(e) => {
                tracing::warn!(error = %e, "cannot read the applications");
                Vec::new()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_installed_applications() {
        let apps = WinApps.load(&[]);
        assert!(!apps.is_empty());
        assert!(
            apps.iter()
                .any(|a| a.packaged || a.target.starts_with("shell:")),
            "Apps folder entries"
        );
        assert!(apps.iter().all(|a| !a.name.is_empty()));
    }
}
