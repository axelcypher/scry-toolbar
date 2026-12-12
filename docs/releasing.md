# Releasing

How a release is made, for maintainers. Users find the installer and how to use it in
[installation](installation.md).

## Branches

- `main` is the default branch and the release channel: every state of `main` is a release with
  the tag `vX.Y.Z`. It gets changes only through a pull request from `dev` (the release pull
  request), merged as a **merge commit** (never squash or rebase, or the histories drift apart).
- `dev` is where development happens. Every feature, fix and Dependabot pull request goes to
  `dev`.
- No direct pushes on `main` or `dev`. A pull request is merged after its review with a grade and
  a green CI (by the thread itself, or by GitHub's auto-merge once it is on in the repository
  settings).

## Workflows

| Workflow | Runs on | Does |
|---|---|---|
| `ci.yml` | pushes on `main` and `dev`, every pull request, by hand | format, clippy, tests (Windows and Linux), MSRV, `cargo deny`, the user interface; the *Release check* for pull requests into `main` |
| `testbuild.yml` | pushes on `dev`, by hand on any branch | the [test build](#test-builds) |
| `release.yml` | pushes on `main`, a tag `v*` pushed by hand, by hand | the [release](#a-release-on-github) |

The **release check** (`scripts/release-check.mjs pr`, tested by
`node --test scripts/release-check.test.mjs` in every CI run) only acts on pull requests into
`main`: the source branch is `dev`; the three versions are valid SemVer and equal; the version is
greater than the greatest tag `v*` (SemVer order, prereleases included) and its tag does not exist
yet; `CHANGELOG.md` has the section `## [X.Y.Z]`.

## Test builds

Every push on `dev` builds a test build: the version stays as it is, the build number is the
number of commits (`git rev-list --count HEAD`), and the app shows it as `X.Y.Z (build N)`. The
workflow keeps `Scry-X.Y.Z.N-windows-x64.msi` and `Scry-X.Y.Z.N-SHA256SUMS.txt` as an artifact
for 14 days and, when it runs on helen (`vars.CI_RUNNER == 'helen'`), copies them flat into the
build folder `vars.TESTBUILD_DIR` (default `F:\Repositories\Builds`); without that folder it only
leaves a notice. It signs like a release when the signing secrets exist, publishes nothing and
never starts the programs it built. Started by hand on another branch it does the same for that
branch.

The updater never offers a test build: it compares only the SemVer version, so a test build
`0.2.0 (build 712)` is not offered the release `0.2.0` (equal) but the next release is.

## When a release is due

Claude decides by this rule, without asking the owner.

All of these hold:

- CI on `dev` is green, and every change since the last release has its review with a grade.
- A test build of the current `dev` is in the build folder, and the owner has no open objection
  to it.
- No half-finished feature is on `dev` (otherwise wait, or make it switchable).

And at least one of these:

- A bug the owner reported is fixed and confirmed in the test build: patch release at once.
- A security hole is fixed: patch release at once.
- A feature is complete on `dev` and confirmed in the test build.
- Unreleased changes have been on `dev` for at least 7 days (collective release).

"Confirmed" means: the owner explicitly approved the test build, or 48 hours after the note about
the test build there is no objection.

### Which version

- Patch (`X.Y.Z+1`): bug fixes, small improvements without new settings, dependency updates.
- Minor (`X.Y+1.0`): new features, new settings or configuration keys, changed behaviour.
- Major: only by decision of the owner.
- Prerelease `X.Y.Z-rc.N` before a risky release (updater, installer, data migration): offered
  only in the update channel *Prereleases*; the final `X.Y.Z` follows after confirmation.
- A release always raises the version. A version that was already released, or that test builds
  carried before the version pull request, is never released again. Scry's first release is
  therefore greater than `0.1.0` when test builds of `0.1.0` were handed out (the test builds
  from `dev` carry `0.1.0` until the first version pull request).

### Steps

1. Pull request `release/vX.Y.Z` → `dev`: raise the version in all three places (below), turn
   *Unreleased* in `CHANGELOG.md` into the section `## [X.Y.Z] - YYYY-MM-DD`. Review with a grade,
   green CI, merge. That section is the text of the GitHub release (see
   [release text](#release-text)).
2. Pull request `dev` → `main` "Release X.Y.Z": CI including the release check green, then merge
   as a merge commit.
3. The release workflow builds on the push to `main`, sets the tag `vX.Y.Z` and publishes the
   GitHub release; the apps' automatic update finds it there.

Nothing else is merged into `dev` between steps 1 and 2. Hotfixes take the same way (fix pull
request → `dev` → release).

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
   `Scry-<X.Y.Z>.<build>-windows-x64.msi` with `Scry-<X.Y.Z>.<build>-SHA256SUMS.txt` (the
   numeric part of the version, as in the MSI version), where earlier builds stay:

   ```powershell
   .\scripts\release.ps1 -Out D:\Builds
   ```

### Version numbers

| Where | Value |
|---|---|
| `Cargo.toml` (`[workspace.package]`), `app/tauri.conf.json`, `ui/package.json`; what the updater compares | `0.1.0` (a release may add a suffix such as `-rc.1`) |
| Shown to people: settings (*About*, *Updates*), `scryctl --version`, `scryctl ping`, the log line at the start | `0.1.0 (build 177)`, exactly so (lower-case "build", also in German); a local `cargo build` shows `0.1.0` |
| MSI version (Windows' list of apps), file names of test builds and in an `-Out` folder | `0.1.0.177` |
| File name in `dist\` and in a release | `Scry-0.1.0-windows-x64.msi` (the app version, suffix included) |

The **build number** N is `git rev-list --count <commit>` (a checkout with the whole history):

- test build (push on `dev`, started by hand on a branch): `<commit>` is `HEAD`;
- release on `main`: when `HEAD` is a merge commit (two parents), `<commit>` is `HEAD^2`, the
  `dev` commit the release comes from, else `HEAD`. A release so has the number of the test build
  of the same code, and later test builds have greater numbers.

`scripts/release-check.mjs build-number [release]` prints it; the workflows pass it as
`SCRY_BUILD_NUMBER`. `release.ps1` takes `SCRY_BUILD_NUMBER` when set, else
`git rev-list --count HEAD` (the old counter `dist\build-number.txt` is gone), and passes it to the
builds of `scry.exe` and `scryctl.exe`, which embed it at build time
(`option_env!("SCRY_BUILD_NUMBER")` in `scry_common::version`). Unset or `0` means a local build
that shows the version alone. N must fit the fourth field of a Windows version (1–65535).
Windows Installer compares the first three fields only; the installer replaces an installed Scry
of any version (downgrades included), so every build can be installed over the last one.

The overlay exists only in the script, so a normal `cargo build` does not need `scryctl.exe`.
`CARGO_TARGET_DIR` is honoured. The bundler uses WiX 3.14 (downloaded once into
`%LOCALAPPDATA%\tauri`).

## Code signing

Test builds and releases are signed with the self-issued **Latinum** code signing certificate
(subject `CN=Latinum`, thumbprint `ACBC5CA496DA5A78048D7257EFC973874D5233E3`, valid until 2036-11-29).
All Latinum apps (Tessera, Castellan, Cavea, Scry, Fenestra) share it, so a user who trusts it
once trusts all of them ([installation](installation.md#signature)). It was created on the
owner's PC on 2026-12-02; the private key exists only there, in the owner's backup and in the
repository secrets `LATINUM_SIGN_PFX_BASE64` (the `.pfx`, base64)
and `LATINUM_SIGN_PASSWORD` (its password), which every Latinum repository has under these names.

`packaging\sign.ps1` is called by the bundler once per file in the right order: `scryctl.exe`
and `scry.exe` before they go into the MSI, then the two WiX extension DLLs the bundler uses
(`WixUIExtension.dll`, `WixUtilExtension.dll`; signing them is harmless), the MSI last. It signs
with `signtool` (SHA-256, an RFC 3161 timestamp; a timestamp server that does not answer gets two
more tries, then the build fails) when these variables are set:

| Variable | Meaning |
|---|---|
| `SCRY_SIGN_PFX` | Path of the `.pfx` file of the Latinum certificate |
| `SCRY_SIGN_PASSWORD` | Its password |
| `SCRY_SIGN_TIMESTAMP` | Timestamp server (default `http://timestamp.digicert.com`) |

It accepts only the Latinum certificate: its public part is checked in as
`packaging\latinum-codesign.cer`, a file signed by another certificate fails the build, and so
does an `installation.md` that does not name the thumbprint of that file (the CI checks the
certificate, both documents and the workflows on every pull request:
`scripts/signing.test.mjs`). Windows does not trust the self-issued certificate on the runner,
so `signtool verify /pa` would fail; the script checks each file with `Get-AuthenticodeSignature`
instead (signed by exactly that certificate, status `Valid` or `UnknownError` for an untrusted
root, with a timestamp). The password reaches `signtool` on its command
line, where other processes of the runner could see it for the duration of the call.

Without `SCRY_SIGN_PFX` it signs nothing and says so; a local build or a test build goes on
unsigned (the test build with a warning). Only test builds of `dev` get the certificate; one
started by hand from another branch stays unsigned. A release that would be published fails
without the secrets. Renewing the certificate means: new secrets in every Latinum repository,
the new `packaging\latinum-codesign.cer`, the new thumbprint here and in
[installation](installation.md#signature), and a note in the changelog.

A certificate Windows trusts out of the box (no SmartScreen warning, a known publisher) would need
a hardware module or a cloud signing service (Azure Artifact Signing, SignPath, a CA's cloud
HSM); `sign.ps1` then needs a mode for that service, the order stays the same. Tessera's
[releasing notes](https://github.com/axelcypher/tessera-wm/blob/main/docs/releasing.md#code-signing)
compare these services.

## A release on GitHub

CI and release jobs run on the owner's own runners on helen while the repository variable
`CI_RUNNER` is `helen` (Linux: `helen-linux`, Windows: `[self-hosted, windows, helen]`). A watcher
in the homelab deletes the variable when helen is unreachable, and new jobs then run on
`ubuntu-latest` and `windows-latest`. Jobs already queued for helen stay there. The variable is
managed by that watcher only. The repository is private, so pull requests from forks do not reach
the own runners.

The version pull request (step 1 of [the steps](#steps)) sets the version in `Cargo.toml`
(`[workspace.package] version`), in `app/tauri.conf.json` (`version`) and in `ui/package.json`,
runs `cargo check --workspace` so `Cargo.lock` follows, and turns the *Unreleased* section of
`CHANGELOG.md` into `## [X.Y.Z] - YYYY-MM-DD`. Then `.github/workflows/release.yml` on every
push on `main`:

1. *plan* (`scripts/release-check.mjs plan`) reads the three versions, which must agree. When the
   tag `vX.Y.Z` exists, the run ends with a notice. Otherwise the version must be greater than
   every tag, and the build number is counted as above (`HEAD^2` of the merge commit).
2. *build* runs every check (`cargo fmt`, `clippy`, `test`, `npm run check`, `npm test`) and
   `scripts\release.ps1` with that build number, signed with the secrets
   `LATINUM_SIGN_PFX_BASE64` and `LATINUM_SIGN_PASSWORD` (without them the run fails; only that
   step sees them, and the certificate file is removed right after). The checkouts keep no token.
3. *publish*, the only job allowed to write to the repository, checks that both files are there
   and that `SHA256SUMS.txt` names the MSI, then hands over to the shared release step of the
   Latinum apps, `axelcypher/ci-workflows/.github/actions/github-release@v1`: it sets the tag
   `vX.Y.Z` on the pushed commit and publishes the MSI (`Scry-<version>-windows-x64.msi`) and
   `SHA256SUMS.txt` as a GitHub release titled `vX.Y.Z`, as a prerelease when the version has a
   suffix such as `-rc.1`; a second run only adds missing files. A tag created with
   `GITHUB_TOKEN` starts no further workflow, which is why this run publishes itself.

The old ways stay: a tag `vX.Y.Z` pushed by hand on a commit of `main` builds and publishes the
same way (the tag must match the versions; use either this or the merge, not both for one
version). Started by hand (*Actions → Release → Run workflow*), the workflow builds and keeps
the files as an artifact without publishing anything.

### Release text

The text of a GitHub release is always the section `## [X.Y.Z]` of `CHANGELOG.md`, nothing else
(no list of pull requests generated by GitHub, no file per version). The changelog is in English
and follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/): `## [Unreleased]` at
the top, then `## [X.Y.Z] - YYYY-MM-DD` per version (prereleases the same), below it only
`### Added`, `### Changed`, `### Deprecated`, `### Removed`, `### Fixed` and `### Security` in
this order, with `- ` bullets; a topic may lead a bullet in bold (`- **Topic:** …`). The release
step fails before publishing anything when the section is missing or empty; the release check
already requires it on the pull request into `main`. To see the text of a version locally:
`bash release.sh notes X.Y.Z CHANGELOG.md` with `release.sh` from the action's folder in
`axelcypher/ci-workflows`.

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

