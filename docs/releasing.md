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
   `packaging\sign.ps1` as `signCommand`, and the WiX fragment `packaging\wix\path.wxs` that puts
   the install folder on the system `PATH`,
4. copies the MSI to `dist\` and writes `dist\SHA256SUMS.txt`.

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
   repository, publishes the MSI and `SHA256SUMS.txt` as a GitHub release, as a prerelease when
   the version has a suffix such as `-rc.1`. Started by
   hand (*Actions → Release → Run workflow*), it builds and keeps the files as an artifact
   without publishing anything.
