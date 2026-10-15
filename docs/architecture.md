# Architecture

Scry is a keyboard-first launcher for Windows 10/11. A global hotkey opens a search box; results
come from local sources (files, applications, Obsidian notes, calculator, system commands) and
from the homelab (Proxmox, Komodo, Kubernetes, Home Assistant, OPNsense, UniFi, …). Results carry
actions; risky actions ask for confirmation. A status hub polls the homelab and publishes a health
summary that other programs (the Tessera bar) read over a local IPC channel.

## Goals

| Goal | Consequence |
|---|---|
| Opens instantly | The process stays resident; the window is created hidden at start-up and only shown. First results within one frame of typing for local sources (budget 16 ms), remote results stream in. |
| Low load | Idle CPU ≈ 0: no timers while hidden except the status poller (interval per source, default 60 s, backed off on errors, paused on battery saver / fullscreen). |
| Never blocks | Every provider runs on the async runtime with its own deadline; a slow or dead system only removes its own results. |
| Safe | Secrets never touch the config file or logs. Destructive actions need confirmation; integrations can be limited to read-only. |
| Testable | All logic lives in UI-free crates. Integrations are tested against recorded API responses (mock HTTP server). |
| Configurable | One TOML file with a JSON schema, validated with readable messages, reloaded live. Every option is also editable in the settings window. |

## Processes

```text
scry.exe (resident, tray)                         scryctl.exe (CLI)
 ├─ Tauri shell: launcher window, settings window  │  show [query] · status · reload
 ├─ Engine: query → providers → ranked results     │  secrets set/get/delete · config check
 ├─ Status hub: periodic health polling             └──── named pipe ────┐
 ├─ IPC server (named pipe, per user) ◀─────────────────────────────────┘
 │                                       ◀──── Tessera bar (status widget)
 └─ Child processes on demand: claude / codex CLI, Everything IPC
```

## Crates

| Crate | Responsibility |
|---|---|
| `scry-common` | Paths, logging (rolling files, redaction), shared error and time helpers. |
| `scry-config` | Config model, defaults, validation with readable messages, JSON schema, live reload. |
| `scry-secrets` | `SecretRef` (`credman:`, `vault:`, `env:`), resolvers for Windows Credential Manager and HashiCorp Vault (KV v2), cache, `SecretString`. |
| `scry-net` | HTTP client factory: timeouts, retries with backoff, TLS options (custom CA, SHA-256 fingerprint pinning for self-signed hosts), header redaction. |
| `scry-core` | Domain model (`Query`, `Item`, `Action`, `Provider`), query routing by keyword, fuzzy ranking with frecency, streaming search with cancellation, action policy and audit log, history store. |
| `scry-local` | Local providers: Everything, applications, Obsidian, calculator and units, web search shortcuts, system commands, open windows. |
| `scry-integrations` | One module per homelab system: typed API client, search provider, actions, status source. |
| `scry-status` | Status hub: scheduling, health model, change events, history. |
| `scry-ai` | Claude Code and Codex CLI runners (streamed output, cancellation, sessions). |
| `scry-ipc` | Named pipe protocol (JSON lines), server and client. |
| `scry-win` | Win32: global hotkey, foreground activation, fullscreen detection, autostart, single instance, icons. |
| `app/` (`scry-app`) | Tauri glue: commands and events between engine and UI, windows, tray. |
| `ui/` | Svelte 5 + TypeScript front end (launcher and settings). |
| `scryctl` | Command line client. |

Dependencies point downwards only: `app → {core, local, integrations, status, ai, ipc, win} →
{net, secrets, config} → common`. `scry-core` knows no concrete provider.

## Search pipeline

1. **Parse.** The input is split into an optional keyword and the rest: `px web` routes to the
   Proxmox provider, `ha licht` to Home Assistant, `= 2*21` to the calculator, `>` to commands.
   Without a keyword every provider marked `global` takes part. Keywords are configurable.
2. **Fan out.** The engine assigns the query a generation number and calls every selected provider
   concurrently with a deadline (`search_timeout_ms`, default 1500). Each provider streams
   batches back over a channel. A new keystroke cancels the previous generation.
3. **Rank.** Items are scored with a fuzzy matcher (Smith-Waterman style, `nucleo-matcher`) on
   title, then aliases and subtitle, combined with frecency (how often and how recently an item
   was chosen for a similar query) and the provider weight. Ties are broken stably by provider
   order and title.
4. **Deliver.** The UI receives incremental updates (`generation`, items, provider state such as
   `loading`, `error`, `unauthorised`) and keeps the selection stable while results arrive.

## Items and actions

An `Item` has a stable id (`<provider>:<instance>:<kind>:<native id>`), title, subtitle, icon,
optional badges (state, tags), a preview (key-value table or Markdown) and a list of actions.
The first action is the default (Enter); others are reachable with Ctrl+Enter, Shift+Enter, Tab
(action panel) and their own shortcuts.

Actions are described, not executed, by providers: `Open(url)`, `Launch(path, args)`,
`Copy(text)`, `RevealInExplorer(path)`, `Invoke(provider action id, arguments)`. Each action has a
risk level:

| Risk | Example | Behaviour |
|---|---|---|
| `safe` | open, copy, reveal | runs immediately |
| `confirm` | start VM, deploy stack, toggle light | runs immediately unless `confirm_level` is stricter |
| `dangerous` | stop / reboot VM, restart device, delete | inline confirmation (type Enter twice or press the shown key) |

Per integration instance `mode = "read-only"` hides every non-`safe` action. Every executed
`Invoke` is written to an audit log (time, item, action, result, never secrets).

## Secrets

Config values that hold credentials are `SecretRef`s:

```toml
[[proxmox]]
name = "cluster"
url = "https://pve.example.internal:8006"
token_id = "scry@pve!launcher"
token_secret = "credman:scry/proxmox"            # Windows Credential Manager (default)
# token_secret = "vault:kv/scry/proxmox#secret"  # HashiCorp Vault, KV v2, field "secret"
# token_secret = "env:SCRY_PROXMOX_SECRET"
```

The Vault resolver authenticates with a token stored in the Credential Manager (or AppRole) and
caches values in memory with a TTL. If Vault is sealed or unreachable, the affected instances
report `unauthorised` with the reason and every other integration keeps working. Resolved values
live in `SecretString` (zeroised on drop, redacted in `Debug`).

## Status hub

Integrations that implement `StatusSource` report a list of `Health` entries (`ok`, `degraded`,
`down`, `unknown`, with a short text and a link). The hub polls each source on its own interval,
debounces flapping (a state must hold for two polls before `down` is reported), keeps a short
history and emits change events. Consumers:

- the launcher (a status line under the search box, the `status` keyword),
- tray icon colour and optional Windows notifications on changes,
- the IPC channel (`status` request and `subscribe` notifications) for the Tessera bar.

## IPC

Same conventions as `tessera-ipc`: a per-user named pipe
`\\.\pipe\scry-<session id>-<user SID>`, DACL limited to the user and `SYSTEM`, one JSON
document per line. See [ipc.md](ipc.md) once phase 7 lands.

## AI

`scry-ai` starts the official CLIs (`claude -p --output-format stream-json`,
`codex exec --json`) as child processes with the user's own login, streams their output into the
launcher and can continue a session. Scry never reads, copies or stores their credentials. Usage
counts against the user's plan.

## Windows specifics

| Problem | Approach |
|---|---|
| Focus stealing rules | Show through `SetForegroundWindow` after an `AllowSetForegroundWindow`/input-simulation fallback, verified with `GetForegroundWindow`; the hotkey thread owns the activation. |
| Fullscreen games | `SHQueryUserNotificationState` plus a monitor-covering foreground window check; the hotkey can be ignored or the window shown on another monitor (setting). |
| Autostart | `HKCU\…\Run` for normal start; a scheduled task for "start elevated" (optional). |
| Elevation | Scry runs unelevated by default; launching elevated programs uses `runas`. |
| Multiple monitors / DPI | The window opens on the monitor with the cursor (setting: focused window, primary), per-monitor DPI aware v2. |
