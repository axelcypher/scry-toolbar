# Installation

## With the installer

1. Run `Scry_<version>_x64_en-US.msi` (from a release, or built with
   [`scripts/release.ps1`](releasing.md)). The installer is not signed yet: Windows SmartScreen
   may ask once ("More info" → "Run anyway"). Compare the file with `SHA256SUMS.txt` first:
   `Get-FileHash .\Scry_0.1.0_x64_en-US.msi`.
2. It installs per machine into `C:\Program Files\Scry` (`scry.exe`, `scryctl.exe`), adds a Start
   menu entry and a desktop shortcut and puts the folder on the system `PATH`, so `scryctl` works
   in consoles opened afterwards and in the Tessera bar. Programs that were running during the
   installation keep their old `PATH`: restart Tessera (or sign out and in) before using the
   widget.
3. Start Scry from the Start menu. It stays in the tray; `Alt+Space` opens the launcher. With
   `general.autostart` (on by default) it starts with Windows.

Scry needs the WebView2 runtime (part of Windows 11; the installer fetches it on Windows 10 if
it is missing). Everything (for files) is optional and installed separately.

## Updating and removing

A newer MSI replaces the installed version; the configuration (`%APPDATA%\Scry\scry.toml`), the
history and the logs stay. Remove Scry under *Settings → Apps*: that removes the programs, the
Start menu entry and the `PATH` entry. Scry's own files stay and can be deleted by hand:

| What | Where |
|---|---|
| Configuration | `%APPDATA%\Scry` |
| History, audit log, logs, cache | `%LOCALAPPDATA%\Scry` |
| Credentials | Windows Credential Manager, entries `scry/…` (`scryctl secrets list`, or the settings page "Credentials") |
| Autostart | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Scry` (switch off `general.autostart` before removing Scry, or delete the value) |

## Without the installer

Build `scry.exe` as described in [Trying Scry](testing.md) and start it from any folder.
`scryctl.exe` is built with `cargo build --release -p scry-cli`; put it next to `scry.exe` or on
`PATH`.

## The Tessera bar

See [Tessera bar](tessera.md).
