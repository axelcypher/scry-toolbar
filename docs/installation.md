# Installation

## With the installer

1. Run `Scry-<version>-windows-x64.msi` (from a release, or built with
   [`scripts/release.ps1`](releasing.md)). The installer and the programs are signed with the
   self-issued Latinum certificate (see [Signature](#signature)); Windows SmartScreen may still
   ask once ("More info" → "Run anyway"). Compare the file with `SHA256SUMS.txt` first:
   `Get-FileHash .\Scry-0.1.0-windows-x64.msi`.
2. It installs per machine into `C:\Program Files\Scry` (`scry.exe`, `scryctl.exe`), adds a Start
   menu entry and a desktop shortcut and puts the folder on the system `PATH`, so `scryctl` works
   in consoles opened afterwards and in the Tessera bar. Programs that were running during the
   installation keep their old `PATH`: restart Tessera (or sign out and in) before using the
   widget.
3. Start Scry from the Start menu. It stays in the tray; `Alt+Space` opens the launcher. With
   `general.autostart` (on by default) it starts with Windows.

Scry needs the WebView2 runtime (part of Windows 11; the installer fetches it on Windows 10 if
it is missing). Everything (for files) is optional and installed separately.

## Signature

`scry.exe`, `scryctl.exe` and the MSI of releases and test builds are signed with Authenticode,
with the self-issued **Latinum** code signing certificate that all Latinum apps (Tessera,
Castellan, Cavea, Scry, Fenestra) share, and with a timestamp. Windows does not know a
self-issued certificate: SmartScreen still warns about the download, and the administrator prompt
shows an unknown publisher, unless you trust the certificate (below). The signature still shows
that the file is unchanged since it was signed with this certificate. Check it in PowerShell:

```powershell
$signature = Get-AuthenticodeSignature .\Scry-<version>-windows-x64.msi
$signature.SignerCertificate.Thumbprint
$signature.Status
```

The thumbprint must be `ACBC5CA496DA5A78048D7257EFC973874D5233E3` (subject `CN=Latinum`). The status
is `UnknownError` as long as Windows does not trust the certificate, and `Valid` after you
trusted it; `NotTrusted` means the certificate is blocked on this PC (in the *Untrusted
Certificates* store), and `HashMismatch` or `NotSigned` mean the file is damaged or not the one
that was signed.

**Optional: trusting the certificate.** Only if you trust the source of the file. Windows then
trusts **everything** signed with this certificate, i.e. all Latinum apps, and shows *Latinum*
as the publisher. In a PowerShell window started as administrator, in the download folder:

```powershell
$signature = Get-AuthenticodeSignature .\Scry-<version>-windows-x64.msi
if ($signature.SignerCertificate.Thumbprint -ne 'ACBC5CA496DA5A78048D7257EFC973874D5233E3') { throw 'Wrong certificate.' }
Export-Certificate -Cert $signature.SignerCertificate -FilePath latinum-codesign.cer
Import-Certificate -FilePath latinum-codesign.cer -CertStoreLocation Cert:\LocalMachine\Root
Import-Certificate -FilePath latinum-codesign.cer -CertStoreLocation Cert:\LocalMachine\TrustedPublisher
```

The certificate then sits in *Trusted Root Certification Authorities* (a self-issued certificate
is its own root) and in *Trusted Publishers*. If you trusted it once for another Latinum app,
nothing needs to be done. To undo it, delete it from both stores (`certlm.msc`). The same public
certificate is in the repository as [`packaging/latinum-codesign.cer`](../packaging/latinum-codesign.cer).

Scry's updater checks the MSI against `SHA256SUMS.txt`, not its signature.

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

## Automatic updates

Scry looks for a new version on GitHub every 6 hours (page *Updates* in the settings, section
[`[update]`](configuration.md#update)): an interval after the last successful check, which it
remembers across restarts, and not before a minute after the start. The first check after a
start is therefore due at the later of "start + 1 minute" and "last check + interval"; *Check
now* works at any time. A version found for the first time is announced once: a Windows
notification, the tray entry *Install update x.y.z …* and a note in the tray tooltip. Nothing is
installed without your confirmation.

**Installing.** *Install …* (on the settings page, in the tray or by clicking the notification)
shows the installed and the new version with the release notes. *Install now* downloads the
MSI, checks it against `SHA256SUMS.txt` of the release (and its size), keeps it locked against
changes and starts `msiexec /i … /passive /norestart`. Windows asks for administrator rights;
the installer closes Scry, replaces it and starts it again quietly in the tray
(`AUTOLAUNCHAPP`, started with `--after-update`). Cancelling the prompt leaves the update
offered. If the installer reports exit code 3010, the update is installed but Windows must be
restarted to finish (files in use are replaced then); the page says so, and the previous version
keeps running until then. That version is not offered again until Windows was started again or
it runs (Scry remembers this in `update.json`, also when only Scry is started again).

**Rights after the restart.** The installer starts Scry from inside the installation, which runs
with administrator rights after the prompt, so the new Scry may come back elevated. Scry does not
rely on how the installer starts it: started with `--after-update` and elevated, it asks the
desktop's Explorer to start it again (with `--autostart`, through the shell's
`IShellDispatch2::ShellExecute`), so that the new process gets the user's normal rights, and ends
before its tray, hotkey or IPC exist. The new start carries no `--after-update`, so this happens
at most once. If it fails (no Explorer, no answer within 10 s), Scry keeps running elevated and
logs a warning; it then installs no update and `scryctl` does not reach it until it is started
normally.
The installer and its log (`install-<version>.log`) are kept in `%LOCALAPPDATA%\Scry\updates`
until the next update; what the updater remembers (last check, the release found, which
version was announced) is in `%LOCALAPPDATA%\Scry\update.json`.

**Access token.** While the repository is private, GitHub shows its releases only with a
token. Store a fine-grained token with *Contents: Read* on `axelcypher/scry-toolbar` in the
Windows Credential Manager; `cmdkey` asks for it, so it does not end up in the shell history:

```powershell
cmdkey /generic:latinum/github/releases /user:token /pass
```

Scry reads the entry at each check and sends the token only to `api.github.com`; the download
itself is redirected to GitHub's storage (`objects.githubusercontent.com`,
`release-assets.githubusercontent.com` or `github-releases.githubusercontent.com`, https only)
and fetched there without the token. The token is never logged or written to `update.json`;
the settings page shows only whether one is used. Without a token, a private repository gives
"The repository is private: store a token …"; a token without access, "The token has no access
to axelcypher/scry-toolbar"; an expired one, "invalid or expired"; 403/429 mean GitHub's limit
of requests per hour.

**Copies without the installer** (built with `cargo`, or copied elsewhere) are recognised: Scry
asks Windows Installer for the folder of the installed product (by its upgrade code) and
compares it with the folder of the running `scry.exe`. Such a copy only shows the new version
and opens the release page: page and tray say *x.y.z on the release page …* instead of
*Install …*, and the page says why. A Scry that runs with administrator rights does not start
the installer either.

Not yet verified on a real Windows installation: that the installer's Restart Manager closes
the running Scry (it ends on `WM_ENDSESSION`), that `AUTOLAUNCHAPP` starts it again, with which
rights it does (Task Manager, column *Elevated*), that the restart through Explorer then leaves
exactly one Scry with normal rights (log line "starting it again with the user's rights"), and
the notification (it needs the Start menu entry of the MSI, which carries Scry's app ID).

## Without the installer

Build `scry.exe` as described in [Trying Scry](testing.md) and start it from any folder.
`scryctl.exe` is built with `cargo build --release -p scry-cli`; put it next to `scry.exe` or on
`PATH`.

## The Tessera bar

See [Tessera bar](tessera.md).
