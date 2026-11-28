# Releasing

How a release is made, for maintainers. Users find the installer and how to use it in
[installation](installation.md).

## The installer, locally

```powershell
.\scripts\release.ps1
```

1. builds the user interface (`ui\dist`, embedded into `scry.exe`),
2. builds `scryctl.exe` and copies it to `app\binaries\scryctl-<target triple>.exe`, where the
   Tauri bundler expects a sidecar,
3. runs the bundler for the MSI with a configuration overlay: `scryctl` as external binary,
   `packaging\sign.ps1` as `signCommand`, the WiX fragment `packaging\wix\path.wxs` that puts
   the install folder on the system `PATH`, and the MSI version (below),
4. copies the MSI to `dist\Scry-<version>-windows-x64.msi` (replacing the one there; `<version>`
   is the app version such as `0.2.0` or `0.2.0-rc.1`) and writes `dist\SHA256SUMS.txt` with
   that name; with `-Out <folder>` (or `SCRY_BUILD_OUT`) also to that folder as
   `Scry-<version>.<build>-windows-x64.msi` with `Scry-<version>.<build>-SHA256SUMS.txt`, where
   earlier builds stay:

   ```powershell
   .\scripts\release.ps1 -Out D:\Builds
   ```

### Version numbers

| Where | Value |
|---|---|
| `Cargo.toml`, `app/tauri.conf.json`, `ui/package.json`, `scry --version`, the about page | `0.1.0` (a release may add a suffix such as `-rc.1`) |
| MSI version (Windows' list of apps), file names in an `-Out` folder | `0.1.0.<build>` |
| File name in `dist\` and in a release | `Scry-0.1.0-windows-x64.msi` (the app version, suffix included) |

Windows Installer versions are numeric; the fourth field only tells builds apart. The build
number is `SCRY_BUILD_NUMBER` when set (the release workflow passes its run number), else the
next number of `dist\build-number.txt`: local builds count up from 1, and the counter only
moves when a build succeeded. Windows Installer compares the first three fields only; the
installer replaces an installed Scry of any version (downgrades included), so every build can
be installed over the last one.

The overlay exists only in the script, so a normal `cargo build` does not need `scryctl.exe`.
`CARGO_TARGET_DIR` is honoured. The bundler uses WiX 3.14 (downloaded once into
`%LOCALAPPDATA%\tauri`).

## Code signing

`packaging\sign.ps1` is called by the bundler once per file in the right order: `scryctl.exe`
and `scry.exe` before they go into the MSI, then the two WiX extension DLLs the bundler uses
(`WixUIExtension.dll`, `WixUtilExtension.dll`; signing them is harmless), the MSI last. It signs with `signtool` (SHA-256, an
RFC 3161 timestamp) and verifies the result, when these variables are set:

| Variable | Meaning |
|---|---|
| `SCRY_SIGN_PFX` | Path of a `.pfx` file with the code signing certificate |
| `SCRY_SIGN_PASSWORD` | Its password |
| `SCRY_SIGN_TIMESTAMP` | Timestamp server (default `http://timestamp.digicert.com`) |

Without `SCRY_SIGN_PFX` it signs nothing and says so; the build goes on unsigned. A `.pfx`
works for a certificate whose key can be exported (an internal CA). Publicly trusted code
signing certificates live in a hardware module or a cloud signing service (Azure Artifact
Signing, SignPath, a CA's cloud HSM); `sign.ps1` then needs a mode for that service, the order
stays the same. Tessera's [releasing notes](https://github.com/axelcypher/tessera-wm/blob/main/docs/releasing.md#code-signing)
compare these services.

## A release on GitHub

CI and release jobs run on the owner's own runners on helen while the repository variable
`CI_RUNNER` is `helen` (Linux: `helen-linux`, Windows: `[self-hosted, windows, helen]`). A watcher
in the homelab deletes the variable when helen is unreachable, and new jobs then run on
`ubuntu-latest` and `windows-latest`. Jobs already queued for helen stay there. The variable is
managed by that watcher only. The repository is private, so pull requests from forks do not reach
the own runners.

1. Set the version in `Cargo.toml` (`[workspace.package] version`), in `app/tauri.conf.json`
   (`version`) and in `ui/package.json`; run `cargo check --workspace` so `Cargo.lock` follows;
   turn the *Unreleased* section of `CHANGELOG.md` into the section of the version.
2. Tag the commit on `main` and push the tag:

   ```powershell
   git tag -a v0.2.0 -m "Scry 0.2.0"
   git push origin v0.2.0
   ```

3. `.github/workflows/release.yml` checks that the tag is on `main` and matches the three
   versions, runs every check (`cargo fmt`, `clippy`, `test`, `npm run check`, `npm test`) and
   runs `scripts\release.ps1` (signing when the secrets `SCRY_SIGN_PFX_BASE64` and
   `SCRY_SIGN_PASSWORD` exist; only that step sees them, and the certificate file is removed
   right after). The checkout keeps no token. A second job, the only one allowed to write to the
   repository, checks that both files are there and that `SHA256SUMS.txt` names the MSI, and
   publishes the MSI (`Scry-<version>-windows-x64.msi`) and `SHA256SUMS.txt` as a GitHub
   release, as a prerelease when
   the version has a suffix such as `-rc.1`. Started by
   hand (*Actions → Release → Run workflow*), it builds and keeps the files as an artifact
   without publishing anything.

## What the updater expects

Scry's [automatic updates](installation.md#automatic-updates) offer a release only when all of
this holds; anything else is skipped silently:

- not a draft; the tag is `v<version>` with a SemVer version (`v0.2.0`, `v0.2.0-rc.1`); a
  version with a suffix counts as a prerelease even if the release is not marked as one,
- the assets `Scry-<version>-windows-x64.msi` and `SHA256SUMS.txt` are uploaded under exactly
  these names, and `SHA256SUMS.txt` (`<sha256>  <file name>` per line) lists the MSI.

The MSI must keep the upgrade code `{163883BD-13D3-50AC-8F41-0E76E7CB6C9C}`
(`bundle.windows.wix.upgradeCode` in `app/tauri.conf.json`, the value Tauri derived from the
product name before it was written down): Scry recognises an installed copy by it, and the
installer replaces the old version through it. A test in `app/tests/update_capabilities.rs`
keeps the two places in step.

