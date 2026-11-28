//! Finding the programs.
//!
//! Scry starts only real programs (`.exe`), directly and without a shell. npm installs command
//! line tools as scripts (`codex.cmd`, `codex.ps1`) that run through `cmd.exe` or PowerShell;
//! starting those with a question as argument would let the shell interpret the question (`&`,
//! `|`, `%VAR%`), so they are refused. For Codex, the native `codex.exe` that the npm package
//! ships next to its shim is used instead.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{AiError, ErrorCode};
use crate::tool::Tool;

/// Where a program was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    /// The path in the configuration.
    Configured,
    /// A folder on `PATH`.
    Path,
    /// The native program of the npm package whose shim was configured or is on `PATH`.
    NpmPackage,
}

/// A program that can be started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Located {
    pub program: PathBuf,
    pub source: Source,
}

/// File extensions of scripts that would run through a shell.
const SCRIPT_EXTENSIONS: &[&str] = &["cmd", "bat", "ps1", "vbs", "js", "com"];

fn is_exe(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

/// The file exists (also an app execution alias or a symbolic link, whose target metadata may
/// not be readable).
pub fn exists(path: &Path) -> bool {
    path.is_file() || std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir())
}

/// The native `codex.exe` of an npm installation whose shims are in `dir` (the npm prefix,
/// e.g. `%APPDATA%\npm`). The package `@openai/codex` depends on a platform package
/// (`@openai/codex-win32-x64`, `…-arm64`) with the program under `vendor/<target>/`.
pub fn npm_codex(dir: &Path) -> Option<PathBuf> {
    let mut platforms = vec![
        ("x64", "x86_64-pc-windows-msvc"),
        ("arm64", "aarch64-pc-windows-msvc"),
    ];
    if cfg!(target_arch = "aarch64") {
        platforms.reverse();
    }
    let modules = dir.join("node_modules").join("@openai");
    let mut candidates = Vec::new();
    for (arch, target) in platforms {
        let package = format!("codex-win32-{arch}");
        // Nested below the main package (npm's usual layout) or hoisted next to it.
        for base in [
            modules
                .join("codex")
                .join("node_modules")
                .join("@openai")
                .join(&package),
            modules.join(&package),
        ] {
            let vendor = base.join("vendor").join(target);
            candidates.push(vendor.join("bin").join("codex.exe"));
            candidates.push(vendor.join("codex").join("codex.exe"));
        }
        // Older versions shipped every platform inside the main package.
        let vendor = modules.join("codex").join("vendor").join(target);
        candidates.push(vendor.join("bin").join("codex.exe"));
        candidates.push(vendor.join("codex").join("codex.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn script_only(tool: Tool, script: &Path) -> AiError {
    let hint = match tool {
        Tool::Claude => {
            "install the native build (run `claude install` in a terminal) or set the path of claude.exe"
        }
        Tool::Codex => {
            "the npm package's codex.exe was not found next to it; reinstall Codex or set the path of codex.exe"
        }
    };
    AiError::new(
        ErrorCode::ScriptOnly,
        format!(
            "found only the script {}, which Scry does not start; {hint}",
            script.display()
        ),
    )
    .with_detail(script.display().to_string())
}

/// Finds the program of `tool`: the configured path, else the first folder on `path_var` (the
/// value of `PATH`) with `claude.exe`/`codex.exe`, or, for Codex, an npm shim whose native
/// program can be found. Scripts are never returned.
pub fn locate(
    tool: Tool,
    configured: Option<&Path>,
    path_var: Option<&OsStr>,
) -> Result<Located, AiError> {
    if let Some(path) = configured {
        if is_exe(path) {
            if exists(path) {
                return Ok(Located {
                    program: path.to_path_buf(),
                    source: Source::Configured,
                });
            }
            return Err(AiError::new(
                ErrorCode::NotFound,
                format!("{} does not exist", path.display()),
            )
            .with_detail(path.display().to_string()));
        }
        if tool == Tool::Codex
            && let Some(native) = path.parent().and_then(npm_codex)
        {
            return Ok(Located {
                program: native,
                source: Source::NpmPackage,
            });
        }
        return Err(script_only(tool, path));
    }

    let stem = tool.program().trim_end_matches(".exe");
    let mut script: Option<PathBuf> = None;
    for dir in path_var.map(std::env::split_paths).into_iter().flatten() {
        if dir.as_os_str().is_empty() || !dir.is_absolute() {
            continue;
        }
        let exe = dir.join(tool.program());
        if exists(&exe) {
            return Ok(Located {
                program: exe,
                source: Source::Path,
            });
        }
        let shim = SCRIPT_EXTENSIONS
            .iter()
            .map(|ext| dir.join(format!("{stem}.{ext}")))
            .chain(std::iter::once(dir.join(stem)))
            .find(|p| p.is_file());
        if let Some(shim) = shim {
            if tool == Tool::Codex
                && let Some(native) = npm_codex(&dir)
            {
                return Ok(Located {
                    program: native,
                    source: Source::NpmPackage,
                });
            }
            script.get_or_insert(shim);
        }
    }
    match script {
        Some(s) => Err(script_only(tool, &s)),
        None => Err(AiError::new(
            ErrorCode::NotFound,
            format!(
                "{} was not found on PATH; install {} or set its path in the settings",
                tool.program(),
                tool.name()
            ),
        )),
    }
}

/// The first `name` (e.g. `wt.exe`) in the folders of `path_var`.
pub fn find_on_path(name: &str, path_var: Option<&OsStr>) -> Option<PathBuf> {
    path_var
        .map(std::env::split_paths)
        .into_iter()
        .flatten()
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| exists(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }

    /// `dir` joined with the parts of `rel` (written with `\\`), one folder at a time, so the
    /// npm layout is built the same way on every platform.
    fn join(dir: &Path, rel: &str) -> PathBuf {
        rel.split('\\')
            .fold(dir.to_path_buf(), |p, part| p.join(part))
    }

    fn path_of(dirs: &[&Path]) -> OsString {
        std::env::join_paths(dirs).unwrap()
    }

    #[test]
    fn finds_the_program_on_path_in_order() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        touch(&b.join("claude.exe"));
        std::fs::create_dir_all(&a).unwrap();
        let path = path_of(&[&a, &b]);
        let found = locate(Tool::Claude, None, Some(&path)).unwrap();
        assert_eq!(found.program, b.join("claude.exe"));
        assert_eq!(found.source, Source::Path);
        touch(&a.join("claude.exe"));
        assert_eq!(
            locate(Tool::Claude, None, Some(&path)).unwrap().program,
            a.join("claude.exe")
        );
    }

    #[test]
    fn nothing_found_is_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        let path = path_of(&[tmp.path()]);
        let e = locate(Tool::Codex, None, Some(&path)).unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
        assert_eq!(
            locate(Tool::Claude, None, None).unwrap_err().code,
            ErrorCode::NotFound
        );
        // Relative folders on PATH are ignored (they would depend on the current folder).
        assert_eq!(
            locate(Tool::Claude, None, Some(OsStr::new("relative;.")))
                .unwrap_err()
                .code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn npm_shims_are_refused_but_codex_uses_its_native_program() {
        let tmp = tempfile::tempdir().unwrap();
        let npm = tmp.path().join("npm");
        touch(&npm.join("claude.cmd"));
        touch(&npm.join("codex.cmd"));
        touch(&npm.join("codex.ps1"));
        let path = path_of(&[&npm]);

        let e = locate(Tool::Claude, None, Some(&path)).unwrap_err();
        assert_eq!(e.code, ErrorCode::ScriptOnly);
        assert!(e.message.contains("claude.cmd"), "{}", e.message);

        // The shim alone: refused with a hint.
        let e = locate(Tool::Codex, None, Some(&path)).unwrap_err();
        assert_eq!(e.code, ErrorCode::ScriptOnly);
        assert!(e.message.contains("codex.exe"), "{}", e.message);

        // With the package layout of npm, its native program is used.
        let native = join(
            &npm,
            r"node_modules\@openai\codex\node_modules\@openai\codex-win32-x64\vendor\x86_64-pc-windows-msvc\bin\codex.exe",
        );
        touch(&native);
        let found = locate(Tool::Codex, None, Some(&path)).unwrap();
        assert_eq!(found.program, native);
        assert_eq!(found.source, Source::NpmPackage);

        // Configured as the shim: the same.
        let found = locate(Tool::Codex, Some(&npm.join("codex.cmd")), None).unwrap();
        assert_eq!(found.program, native);
        // A configured script for Claude is refused.
        let e = locate(Tool::Claude, Some(&npm.join("claude.cmd")), None).unwrap_err();
        assert_eq!(e.code, ErrorCode::ScriptOnly);
    }

    #[test]
    fn a_hoisted_arm64_package_is_found_too() {
        let tmp = tempfile::tempdir().unwrap();
        let native = join(
            tmp.path(),
            r"node_modules\@openai\codex-win32-arm64\vendor\aarch64-pc-windows-msvc\codex\codex.exe",
        );
        touch(&native);
        assert_eq!(npm_codex(tmp.path()), Some(native));
    }

    #[test]
    fn a_configured_program_must_exist_and_be_an_exe() {
        let tmp = tempfile::tempdir().unwrap();
        let exe = tmp.path().join("my claude.exe");
        let e = locate(Tool::Claude, Some(&exe), None).unwrap_err();
        assert_eq!(e.code, ErrorCode::NotFound);
        touch(&exe);
        let found = locate(Tool::Claude, Some(&exe), None).unwrap();
        assert_eq!((found.program, found.source), (exe, Source::Configured));
        for script in ["claude.bat", "claude.ps1", "claude"] {
            let p = tmp.path().join(script);
            touch(&p);
            assert_eq!(
                locate(Tool::Claude, Some(&p), None).unwrap_err().code,
                ErrorCode::ScriptOnly,
                "{script}"
            );
        }
    }

    #[test]
    fn finds_other_programs_on_path() {
        let tmp = tempfile::tempdir().unwrap();
        touch(&tmp.path().join("wt.exe"));
        let path = path_of(&[tmp.path()]);
        assert_eq!(
            find_on_path("wt.exe", Some(&path)),
            Some(tmp.path().join("wt.exe"))
        );
        assert_eq!(find_on_path("nope.exe", Some(&path)), None);
    }
}
