//! The Windows parts of the updater: whether this copy was installed with the installer, whether
//! Scry runs elevated, and `msiexec`.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::ApplicationInstallationAndServicing::{
    INSTALLPROPERTY_INSTALLLOCATION, MsiEnumRelatedProductsW, MsiGetProductInfoW,
};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

use crate::release::hex;
use crate::restart::AFTER_UPDATE_ARG;
use crate::updater::{Problem, System};

/// The upgrade code of Scry's MSI (`bundle.windows.wix.upgradeCode` in `app/tauri.conf.json`;
/// the value Tauri derives from the product name, written down so that it cannot change).
pub const UPGRADE_CODE: &str = "{163883BD-13D3-50AC-8F41-0E76E7CB6C9C}";

/// The folders the installed Scry products are installed in (`InstallLocation`).
fn installed_folders() -> Vec<String> {
    let code = HSTRING::from(UPGRADE_CODE);
    let mut out = Vec::new();
    for index in 0..16u32 {
        // A product code: a GUID in braces, 38 characters and the terminating NUL.
        let mut product = [0u16; 39];
        // SAFETY: `code` is a NUL-terminated string that outlives the call; `product` has the
        // 39 characters the function writes.
        let result =
            unsafe { MsiEnumRelatedProductsW(&code, None, index, PWSTR(product.as_mut_ptr())) };
        if result != ERROR_SUCCESS.0 {
            break;
        }
        let mut buffer = vec![0u16; 1024];
        let mut len = buffer.len() as u32;
        // SAFETY: `product` is NUL-terminated (written above); `buffer` holds `len` characters,
        // which the function updates to the length written.
        let result = unsafe {
            MsiGetProductInfoW(
                windows::core::PCWSTR(product.as_ptr()),
                INSTALLPROPERTY_INSTALLLOCATION,
                Some(PWSTR(buffer.as_mut_ptr())),
                Some(&raw mut len),
            )
        };
        if result == ERROR_SUCCESS.0 {
            let len = (len as usize).min(buffer.len());
            out.push(String::from_utf16_lossy(&buffer[..len]));
        }
    }
    out
}

/// Whether `exe` lies directly in one of `folders` (case-insensitive, trailing separators
/// ignored).
fn in_folder(exe: &Path, folders: &[String]) -> bool {
    let Some(dir) = exe.parent() else {
        return false;
    };
    let normalise = |p: &str| p.trim_end_matches(['\\', '/']).to_lowercase();
    let dir = normalise(&dir.to_string_lossy());
    folders
        .iter()
        .any(|f| !f.trim().is_empty() && normalise(f) == dir)
}

/// Whether the current process runs elevated (`TokenElevation`).
fn current_process_elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo handle of the current process needs no closing; `token` receives a
    // handle that is closed below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) }.is_err() {
        return false;
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut size = 0u32;
    // SAFETY: `elevation` is a TOKEN_ELEVATION of the size passed; `token` is open.
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &raw mut size,
        )
    };
    // SAFETY: `token` was opened above and is not used afterwards.
    let _ = unsafe { CloseHandle(token) };
    result.is_ok() && elevation.TokenIsElevated != 0
}

/// Opens `path` so that nobody can change or delete it while the handle is open (only reading is
/// shared) and checks that its content has the SHA-256 checksum `sha256`.
fn verified_open(path: &Path, sha256: &str) -> Result<std::fs::File, Problem> {
    use sha2::{Digest as _, Sha256};
    use std::io::Read as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_SHARE_READ: u32 = 1;
    let io = |what: &str, e: std::io::Error| {
        Problem::new("io", format!("cannot {what} {}: {e}", path.display()))
            .arg("path", path.display())
            .arg("detail", e)
    };
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|e| io("open", e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buffer).map_err(|e| io("read", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    let actual = hex(&hasher.finalize());
    if actual != sha256 {
        return Err(Problem::new(
            "changed",
            format!(
                "{} changed after it was verified; it was not installed",
                path.display()
            ),
        )
        .arg("path", path.display()));
    }
    Ok(file)
}

/// The arguments of `msiexec`: install with a progress bar and no questions, no restart of
/// Windows, a verbose log, and Scry started again afterwards (`AUTOLAUNCHAPP` of Tauri's MSI)
/// with [`AFTER_UPDATE_ARG`] (one word: `LAUNCHAPPARGS` needs no quotes).
fn msiexec_args(msi: &Path, log: &Path) -> Vec<std::ffi::OsString> {
    vec![
        "/i".into(),
        msi.as_os_str().to_owned(),
        "/passive".into(),
        "/norestart".into(),
        "/l*v".into(),
        log.as_os_str().to_owned(),
        "AUTOLAUNCHAPP=1".into(),
        format!("LAUNCHAPPARGS={AFTER_UPDATE_ARG}").into(),
    ]
}

/// The updater's system on Windows.
#[derive(Debug, Clone, Copy, Default)]
pub struct WinSystem;

impl System for WinSystem {
    fn installable(&self) -> bool {
        std::env::current_exe().is_ok_and(|exe| in_folder(&exe, &installed_folders()))
    }

    fn elevated(&self) -> bool {
        current_process_elevated()
    }

    fn booted_at(&self) -> Option<u64> {
        // SAFETY: GetTickCount64 has no preconditions; it only reads the time since the start.
        let up_ms = unsafe { GetTickCount64() };
        Some(crate::schedule::unix_now().saturating_sub(up_ms / 1000))
    }

    fn install(&self, msi: &Path, log: &Path, sha256: &str) -> Result<i32, Problem> {
        // The file stays open without write or delete sharing until the installer ended: it
        // cannot be swapped between the check below and the installation.
        let _lock = verified_open(msi, sha256)?;
        // The full path: a msiexec.exe elsewhere on the PATH or in the working directory must
        // not run.
        let system_root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let msiexec = system_root.join("System32").join("msiexec.exe");
        let status = std::process::Command::new(&msiexec)
            .args(msiexec_args(msi, log))
            .status()
            .map_err(|e| {
                Problem::new(
                    "installer-failed",
                    format!("cannot start {}: {e}", msiexec.display()),
                )
                .arg("code", -1)
                .arg("log", log.display())
            })?;
        Ok(status.code().unwrap_or(-1))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_running_program_must_lie_in_the_installed_folder() {
        let folders = vec![r"C:\Program Files\Scry\".to_owned()];
        assert!(in_folder(
            Path::new(r"C:\Program Files\Scry\scry.exe"),
            &folders
        ));
        assert!(in_folder(
            Path::new(r"c:\program files\scry\scry.exe"),
            &folders
        ));
        assert!(!in_folder(
            Path::new(r"C:\Users\me\scry\target\release\scry.exe"),
            &folders
        ));
        assert!(!in_folder(
            Path::new(r"C:\Program Files\Scry\sub\scry.exe"),
            &folders
        ));
        assert!(!in_folder(Path::new(r"C:\scry.exe"), &[String::new()]));
    }

    #[test]
    fn msiexec_restarts_scry_quietly() {
        let args = msiexec_args(
            Path::new(r"C:\d\Scry-0.2.1-windows-x64.msi"),
            Path::new(r"C:\d\i.log"),
        );
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "/i",
                r"C:\d\Scry-0.2.1-windows-x64.msi",
                "/passive",
                "/norestart",
                "/l*v",
                r"C:\d\i.log",
                "AUTOLAUNCHAPP=1",
                "LAUNCHAPPARGS=--after-update"
            ]
        );
    }

    #[test]
    fn the_installer_is_checked_and_locked() {
        let dir = std::env::temp_dir().join(format!("scry-win-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Scry-0.2.1-windows-x64.msi");
        std::fs::write(&path, b"installer").unwrap();
        let actual = {
            use sha2::{Digest as _, Sha256};
            hex(&Sha256::digest(b"installer"))
        };
        assert!(verified_open(&path, &"0".repeat(64)).is_err());
        let lock = verified_open(&path, &actual).unwrap();
        assert!(
            std::fs::write(&path, b"swapped").is_err(),
            "writing is refused while it is open"
        );
        assert!(
            std::fs::remove_file(&path).is_err(),
            "deleting is refused while it is open"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"installer",
            "reading is shared"
        );
        drop(lock);
        std::fs::write(&path, b"swapped").unwrap();
        assert_eq!(verified_open(&path, &actual).unwrap_err().code, "changed");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
