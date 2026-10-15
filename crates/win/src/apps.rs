//! Installed applications: Start menu shortcuts and the entries of `shell:AppsFolder`.
//!
//! Desktop programs come from the shortcuts in the Start menu folders (their targets are
//! resolved for "open file location" and as search terms). The Apps folder adds Store apps and
//! the shell's own entries (File Explorer, Control Panel), which have no shortcut file.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, IShellLinkW, SHCreateItemFromParsingName, SIGDN,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellLink,
};
use windows::core::{HSTRING, Interface, w};

/// File types in Start menu folders that start something.
const LAUNCHABLE: &[&str] = &["lnk", "url", "appref-ms", "exe"];
/// Deepest folder level searched below a Start menu folder.
const MAX_DEPTH: usize = 6;
/// Entries per folder tree (protects against a misconfigured extra folder like a whole drive).
const MAX_ENTRIES: usize = 5000;

/// A shortcut or program file found in a Start menu (or extra) folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutApp {
    /// Display name: the file name without extension.
    pub name: String,
    /// The `.lnk`, `.url`, `.appref-ms` or `.exe` file.
    pub file: PathBuf,
    /// Resolved target of a `.lnk` (absent for advertised installer shortcuts and URLs).
    pub target: Option<PathBuf>,
}

/// An entry of `shell:AppsFolder`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellApp {
    pub name: String,
    /// The parsing name inside the Apps folder: an application user model id
    /// (`Microsoft.WindowsCalculator_8wekyb3d8bbwe!App`) or a path-like id of a desktop program.
    pub id: String,
}

impl ShellApp {
    /// A Store (packaged) app.
    pub fn is_packaged(&self) -> bool {
        self.id.contains('!')
    }

    /// The target to open: `shell:AppsFolder\<id>`.
    pub fn target(&self) -> String {
        format!(r"shell:AppsFolder\{}", self.id)
    }
}

/// The Start menu program folders of the machine and the user.
pub fn start_menu_folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("ProgramData") {
        out.push(PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(p) = std::env::var_os("APPDATA") {
        out.push(PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    out
}

/// Runs `f` on a new thread with a single-threaded COM apartment (shell objects need one).
pub fn with_com<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    std::thread::Builder::new()
        .name("scry-com".to_owned())
        .spawn(move || {
            // SAFETY: first COM call on this fresh thread; balanced by CoUninitialize below.
            let init =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            let result = f();
            if init.is_ok() {
                // SAFETY: matches the successful CoInitializeEx above; every COM object created
                // by `f` has been released when it returned.
                unsafe { CoUninitialize() };
            }
            result
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "the COM thread panicked".to_owned())
}

/// Shortcuts and programs below `folders`. Call on a COM thread (see [`with_com`]) to resolve
/// shortcut targets; without COM the targets stay empty.
pub fn shortcuts(folders: &[PathBuf]) -> Vec<ShortcutApp> {
    let resolver = ShortcutResolver::new();
    let mut out = Vec::new();
    'folders: for root in folders {
        let mut count = 0;
        let mut stack = vec![(root.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                let path = entry.path();
                if kind.is_dir() {
                    if depth < MAX_DEPTH {
                        stack.push((path, depth + 1));
                    }
                    continue;
                }
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_lowercase);
                let Some(ext) = ext.filter(|e| LAUNCHABLE.contains(&e.as_str())) else {
                    continue;
                };
                count += 1;
                if count > MAX_ENTRIES {
                    // Most likely a whole drive was added by mistake: stop walking it.
                    tracing::warn!(folder = %root.display(), "too many programs; the rest of the folder is skipped");
                    continue 'folders;
                }
                let name = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let target = if ext == "lnk" {
                    resolver.as_ref().and_then(|r| r.target(&path))
                } else {
                    None
                };
                out.push(ShortcutApp {
                    name,
                    file: path,
                    target,
                });
            }
        }
    }
    out
}

struct ShortcutResolver {
    link: IShellLinkW,
    file: IPersistFile,
}

impl ShortcutResolver {
    fn new() -> Option<Self> {
        // SAFETY: creating the in-process shell link object; fails without COM on this thread.
        let link: IShellLinkW =
            unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.ok()?;
        let file = link.cast::<IPersistFile>().ok()?;
        Some(Self { link, file })
    }

    fn target(&self, lnk: &Path) -> Option<PathBuf> {
        let name = HSTRING::from(lnk.as_os_str());
        let mut buf = [0u16; 1024];
        // SAFETY: loading a shortcut file and reading its target into a fixed buffer; the
        // optional find-data pointer is null.
        unsafe {
            self.file.Load(&name, STGM_READ).ok()?;
            self.link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        (len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

fn display_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    // SAFETY: the returned string is allocated with the COM allocator and freed right after.
    unsafe {
        let p = item.GetDisplayName(kind).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast_const().cast()));
        s
    }
}

/// The entries of `shell:AppsFolder`. Call on a COM thread (see [`with_com`]).
pub fn apps_folder() -> Result<Vec<ShellApp>, String> {
    // SAFETY: COM calls on interfaces owned by this function; enumeration ends at S_FALSE.
    unsafe {
        let folder: IShellItem =
            SHCreateItemFromParsingName(w!("shell:AppsFolder"), None).map_err(|e| e.message())?;
        let items: IEnumShellItems = folder
            .BindToHandler(None, &BHID_EnumItems)
            .map_err(|e| e.message())?;
        let mut out = Vec::new();
        loop {
            let mut batch: [Option<IShellItem>; 32] = Default::default();
            let mut fetched = 0u32;
            let hr = items.Next(&mut batch, Some(&raw mut fetched));
            for item in batch.iter().take(fetched as usize).flatten() {
                if let (Some(name), Some(id)) = (
                    display_name(item, SIGDN_NORMALDISPLAY),
                    display_name(item, SIGDN_PARENTRELATIVEPARSING),
                ) && !name.is_empty()
                {
                    out.push(ShellApp { name, id });
                }
            }
            // S_FALSE (fewer items than asked for) marks the end.
            if hr.is_err() || (fetched as usize) < batch.len() || out.len() > MAX_ENTRIES {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_start_menu_programs_and_store_apps() {
        let (shortcuts, shell) =
            with_com(|| (shortcuts(&start_menu_folders()), apps_folder())).unwrap();
        let shell = shell.unwrap();
        assert!(!shell.is_empty(), "the Apps folder is never empty");
        assert!(shell.iter().all(|a| !a.name.is_empty() && !a.id.is_empty()));
        // A Windows installation has at least a few Start menu shortcuts with targets.
        assert!(
            shortcuts.iter().any(|s| s.target.is_some()),
            "{shortcuts:?}"
        );
    }

    #[test]
    fn extra_folder_without_com_lists_files_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Tools")).unwrap();
        std::fs::write(dir.path().join("Tools").join("tool.exe"), b"MZ").unwrap();
        std::fs::write(dir.path().join("readme.txt"), b"x").unwrap();
        let found = shortcuts(&[dir.path().to_path_buf()]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "tool");
        assert_eq!(found[0].target, None);
    }

    #[test]
    fn packaged_ids() {
        let calc = ShellApp {
            name: "Rechner".into(),
            id: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
        };
        assert!(calc.is_packaged());
        assert_eq!(
            calc.target(),
            r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        );
        assert!(
            !ShellApp {
                name: "Explorer".into(),
                id: "Microsoft.Windows.Explorer".into()
            }
            .is_packaged()
        );
    }
}
