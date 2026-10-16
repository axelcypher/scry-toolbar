# Scry

A keyboard-first launcher for Windows 10/11 with first-class homelab integrations. Press a
hotkey, type, and get files, applications, Obsidian notes, a calculator — and the state of your
Proxmox cluster, Docker stacks, Kubernetes workloads and smart home — with actions on every
result.

> **Status:** all 7 phases are done and reviewed: launcher, settings, hotkey, tray, local
> sources (applications, files via Everything, Obsidian, calculator, web search, system commands,
> windows, recent copies), the homelab integrations with the status overview, Claude Code and
> Codex through their command line programs, and `scryctl` over a per-user named pipe with the
> Tessera bar widget, the MSI installer, a signing hook and the release workflow.
> [Installation](docs/installation.md), [scryctl](docs/scryctl.md), [Tessera bar](docs/tessera.md),
> [trying Scry](docs/testing.md); open review points are in [reviews](docs/reviews/README.md).
> See the [roadmap](docs/roadmap.md), [using the launcher](docs/launcher.md) and
> [the settings window](docs/settings.md).

## Highlights

- **Fast and light.** Resident process, window shown instantly; local results on every
  keystroke, remote systems queried concurrently with deadlines and streamed in.
- **Homelab built in.** Proxmox VE/PBS, Komodo, Docker, Glances, Kubernetes, Argo CD, Home
  Assistant, OPNsense, UniFi, Synology, Vault, Authentik, Uptime Kuma, Traefik, Gitea/GitHub,
  Twitch (who is live) and a service catalogue with health checks ([inventory](docs/roadmap.md#integration-inventory)).
- **Safe actions.** Risk levels with confirmation, read-only mode per integration, audit log.
- **Secrets done right.** Windows Credential Manager by default, HashiCorp Vault optional;
  nothing secret in the config file or the logs.
- **Robust configuration.** One TOML file with schema, live reload, and readable diagnostics
  that disable only the broken part.
- **Status everywhere.** Health summary in the launcher, the tray and — over a local named pipe —
  the Tessera status bar.

## Repository layout

| Path | Content |
|---|---|
| `crates/common` | Paths, logging, redaction |
| `crates/config` | Configuration model, loader, validation, schema, live reload |
| `crates/secrets` | Credential Manager, Vault, environment |
| `crates/net` | HTTP client: TLS trust and pinning, retries, error classification |
| `crates/core` | Search engine: providers, routing, ranking, actions, history, audit |
| `crates/win` | Windows: shell, clipboard, hotkey, focus, fullscreen, monitors, autostart, theme, job objects |
| `crates/ai` | Claude Code and Codex through their command line programs ([AI tools](docs/ai.md)) |
| `crates/ipc` | The named pipe between `scry.exe` and `scryctl` ([IPC](docs/scryctl.md#ipc)) |
| `crates/cli` | `scryctl` ([scryctl](docs/scryctl.md)) |
| `app/` | Tauri application `scry.exe`: windows, tray, commands, built-in providers |
| `ui/` | Svelte 5 + TypeScript user interface (launcher and settings) |
| `docs/` | [Architecture](docs/architecture.md), [configuration](docs/configuration.md), [roadmap](docs/roadmap.md), [releasing](docs/releasing.md), [reviews](docs/reviews/README.md) |
| `packaging/`, `scripts/` | Signing hook, WiX fragment, the installer build ([releasing](docs/releasing.md)) |
| `examples/` | Example configuration |
| `schema/` | JSON schema of `scry.toml` (generated) |

## Development

Requirements: Windows 10/11, Rust 1.90 or newer with the MSVC toolchain (Visual Studio Build
Tools with the C++ workload), Node.js 22 and the WebView2 runtime (part of Windows 11).

```powershell
# user interface (needed before building the app: it embeds ui/dist)
cd ui; npm ci; npm run check; npm test; npm run build; cd ..
# the settings window in a browser with test data (http://127.0.0.1:5174/preview/settings.html)
cd ui; npx vite --config preview/vite.preview.config.ts; cd ..
# run the app with live-reloading UI
cd app; npx --prefix ../ui tauri dev; cd ..

cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# regenerate schema/scry.schema.json after changing the configuration model
$env:SCRY_BLESS = 1; cargo test -p scry-config; Remove-Item Env:SCRY_BLESS
```

The Credential Manager test writes and deletes a credential named `scry-test/<pid>-<line>` of the
current user.

Two tests ask the real, running Everything and are left out of a normal run (their result
depends on Everything, which may be busy indexing a build). Run them on request:

```powershell
cargo test -p scry-win live_query -- --ignored
cargo test -p scry-local live_search -- --ignored
```

The other Everything tests use an invisible stand-in window under an instance of their own
(`set_instance`), so they run, and leave the real Everything alone, whether it runs or not.

## License

MIT, see [LICENSE](LICENSE).
