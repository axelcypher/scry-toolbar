# Scry

A keyboard-first launcher for Windows 10/11 with first-class homelab integrations. Press a
hotkey, type, and get files, applications, Obsidian notes, a calculator — and the state of your
Proxmox cluster, Docker stacks, Kubernetes workloads and smart home — with actions on every
result.

> **Status:** phase 1 of 7 (foundation). The engine, configuration, secrets and HTTP layers are
> in place; the launcher window follows in phase 2. See the [roadmap](docs/roadmap.md).

## Highlights

- **Fast and light.** Resident process, window shown instantly; local results on every
  keystroke, remote systems queried concurrently with deadlines and streamed in.
- **Homelab built in.** Proxmox VE/PBS, Komodo, Docker, Glances, Kubernetes, Argo CD, Home
  Assistant, OPNsense, UniFi, Synology, Vault, Authentik, Uptime Kuma, Traefik, Gitea/GitHub and
  a service catalogue with health checks ([inventory](docs/roadmap.md#integration-inventory)).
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
| `docs/` | [Architecture](docs/architecture.md), [configuration](docs/configuration.md), [roadmap](docs/roadmap.md), [reviews](docs/reviews/README.md) |
| `examples/` | Example configuration |
| `schema/` | JSON schema of `scry.toml` (generated) |

## Development

Requirements: Windows 10/11, Rust 1.90 or newer with the MSVC toolchain (Visual Studio Build
Tools with the C++ workload), and from phase 2 on Node.js 22.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# regenerate schema/scry.schema.json after changing the configuration model
$env:SCRY_BLESS = 1; cargo test -p scry-config; Remove-Item Env:SCRY_BLESS
```

The Credential Manager test writes and deletes a credential named `scry-test/<pid>-<line>` of the
current user.

## License

MIT, see [LICENSE](LICENSE).
