# Architecture

Scry is a keyboard-first launcher for Windows 10/11. A global hotkey opens a search box; results
come from local sources (files, applications, Obsidian notes, calculator, system commands) and
from the homelab (Proxmox, Komodo, Kubernetes, Home Assistant, OPNsense, UniFi, …). Results carry
actions; risky actions ask for confirmation. A status hub polls the homelab and publishes a health
summary that other programs (the Tessera bar) read over a local IPC channel.

This document describes the code as it is. Parts that later phases add are marked *(phase n)*.

## Goals

| Goal | Consequence |
|---|---|
| Opens instantly | The process stays resident; the window is created hidden at start-up and only shown. Local providers answer on every keystroke, remote ones are queried concurrently and stream in. |
| Low load | No work while hidden except the status poller *(phase 4)*; remote providers are only asked after a short pause in typing (`search.remote_debounce`). |
| Never blocks | Every provider runs in its own task with a deadline (`search.timeout`); a slow, failing or panicking provider only affects its own results. |
| Safe | Secrets never touch the config file, logs or error messages. Actions are checked and executed by the engine, not by the user interface. |
| Testable | All logic lives in UI-free crates. Integrations are tested against mock HTTP servers. |
| Configurable | One TOML file with a JSON schema, validated with readable messages, reloaded live. |

## Processes

```text
scry.exe (resident, tray)                         scryctl.exe (CLI)
 ├─ Tauri shell: launcher window, settings window  │  show [query] · settings · status · reload
 ├─ Engine: query → providers → ranked results     │  (secrets list/set/delete, config check: local)
 ├─ Status hub: periodic health polling             └──── named pipe ────┐
 ├─ IPC server (named pipe, per user) ◀─────────────────────────────────┘
 │                                         Tessera bar: `custom` widget runs `scryctl status --bar`
 ├─ Child processes on demand: claude / codex CLI
 └─ Everything (its own process, started by the user or on request):
    queried over its window-message IPC (WM_COPYDATA)
```

## Crates and dependencies

| Crate | Depends on | Responsibility |
|---|---|---|
| `scry-common` | – | Paths, logging (rolling files), redaction of URLs, headers and known secret values; the version shown to people (`X.Y.Z (build N)`, build number embedded from `SCRY_BUILD_NUMBER`). |
| `scry-config` | – | Configuration model, defaults, tolerant loading with diagnostics, validation, JSON schema, live reload. |
| `scry-net` | common, config | HTTP client per system: timeouts, retries of idempotent requests, TLS trust (Windows store, CA file, pinning), response size limits, classified errors without secrets. |
| `scry-secrets` | common, config, net | `SecretRef` resolution: Windows Credential Manager, HashiCorp Vault (KV v2, transition), environment; standard entries of credential fields; the app list for Castellan. |
| `scry-core` | common, config, net, secrets | Domain model, keyword routing, ranking with frecency, concurrent streaming search, action policy, confirmation, audit log, history. |
| `scry-win` | config, core | Win32: shell, clipboard, global hotkey, focus, fullscreen detection, monitors, autostart, theme, notifications (toasts), starting a program with the user's normal rights through Explorer (`unelevated`). |
| `scry-local` | config, core, win (Windows only) | Local providers: applications, files (Everything), Obsidian, calculator, web search, system commands, windows, recently copied. Platform-neutral logic behind small traits (`AppCatalog`, `FileIndex`, `SystemControl`, `WindowSource`), Windows backends in `*_win.rs`. |
| `scry-integrations` *(phases 4–5)* | core, net, secrets, … | One module per homelab system. |
| `scry-ai` | config, core, win (Windows only) | Claude Code and Codex through their command line programs: locating, argument vectors, JSON line parsers, the runner (job object, limits), conversations in memory, the launcher providers `ai`, `cc`, `cx`. |
| `scry-status` | core | Status hub: polling, confirmation of bad states, history, snapshots. |
| `scry-ipc` | – | The protocol between `scry.exe` and `scryctl` and its transport: the per-user named pipe with its security checks. |
| `scry-cli` | common, config, ipc, secrets | `scryctl`. |
| `scry-update` | config, net, secrets | Automatic updates: release selection (SemVer, channel, both assets present; one test, `ReleaseInfo::offered`, for the selection, `update.json` and the installation), schedule, the update task (check, download through the GitHub API with an optional token, SHA-256 check, `msiexec`), `update.json`, and whether a Scry started after an update must restart with the user's rights (`restart.rs`). Windows parts (installed with the MSI? elevated? `msiexec`) in `win.rs`; everything else is tested with fakes. |
| `app/` | everything above | Tauri glue: commands, events, windows, tray. |

`scry-core` knows no concrete provider; it uses `scry-net` and `scry-secrets` only to translate
their errors into provider errors.

## Search pipeline

1. **Route.** The input is split into an optional keyword and the text (`scry_core::query`).
   Word keywords (`px`) activate when followed by a space (`px web`); symbol keywords (`=`, `>`)
   activate immediately (`=2*21`). With a keyword, only the providers owning it are asked; without
   one, every enabled provider with `global = true`. Keywords compare case-insensitively.
2. **Fan out.** Each search gets a generation number and a cancellation token, assigned under
   one lock so the newest of two concurrent searches always wins. Every provider runs in its own
   task with the deadline `search.timeout`; remote providers first wait `search.remote_debounce`.
   A new search cancels the previous one.
3. **Rank** (`scry_core::rank`). `score = (0.7 · m + 0.3 · f) · w`:
   * `m` (0–1.25) is the case-insensitive fuzzy match of the query words (any order, accents
     ignored) against the title (weight 1.0), the item's keywords (0.9) and the subtitle (0.7),
     plus 0.25 for an exact and 0.1 for a prefix title match. Providers that decide relevance
     themselves set `Item::relevance` (clamped to 0–1, NaN dropped). Items matching nothing are
     dropped.
   * `f` (0–1) is the frecency from the history: every past choice counts `0.5^(age/half-life)`,
     five times as much when it was chosen after a query that starts like the current one (or
     that the current one starts with).
   * `w` is the provider weight (0.1–3.0).

   Ties are broken by provider id, then title (case-insensitive), then item id.
4. **Deliver.** After every finished provider the engine sends a `SearchUpdate` with the complete
   ranked list (at most `search.max_results`), the provider states (`pending`, `done`, `failed`,
   `timed-out`) and the keyword scope. The last update has `done = true`; no provider is still
   `pending` in it (a provider that crashed is reported as `failed` with code `crashed`).
5. **Fallback.** When nothing matched, the providers owning the keyword `search.fallback` are
   asked with the whole input (web search).
6. **Recent.** An empty launcher shows recently chosen results from the history.

## Items and actions

An `Item` has an id that is unique within its provider; the engine prefixes it with the provider
id: `<provider id>:<native id>`, e.g. `proxmox.cluster:vm/100` (integration providers are named
`<type>.<instance>`). It has a title, subtitle, icon, badges, extra match keywords, a preview
(table, Markdown, text, image) and a list of actions; the first action is the default. Optional
`gestures` name the action ids a click, a middle click, Ctrl+Enter and Shift+Enter run (unset:
click like Enter, Ctrl/Shift+Enter the second/third action, middle click nothing); whenever
actions are dropped (`Item::retain_actions`, e.g. by the engine's check), a gesture naming a
dropped action is removed with it.

Providers only *describe* actions: `open` (URL, file or folder), `launch` (program),
`copy`, `reveal` (show in Explorer), `set-query` (drill-down) and `invoke` (a provider operation
such as `vm.start`). The engine runs them; the user interface only sends an item id and an action
id, which the engine resolves against its own recent result lists.

| Risk | Example | Confirmation under `actions.confirm` |
|---|---|---|
| `safe` | open, copy, reveal | never |
| `change` | start a VM, deploy a stack, toggle a light | with `"changes"` |
| `dangerous` | stop or reboot a VM, restart a device, delete | with `"dangerous"` (default) and `"changes"` |

Rules the engine enforces for every execution:

* **Confirmation** is two-step: the first call answers `ConfirmationRequired` with a token; only a
  second call with that token runs the action. A token is bound to the item and the action, can
  be used once and expires after two minutes.
* **Read-only.** A provider whose `ProviderInfo::mode` is read-only, or whose
  `[providers.<id>] mode` is `"read-only"`, offers and runs only safe actions.
* **Remote providers** (whose data comes from other machines) may only open `http`/`https`
  addresses; `launch`, `reveal` and other open targets are dropped from their results and refused.
* **Stale results.** A result that is still on screen after a reconfiguration is checked against
  the new provider settings; a result of a removed provider runs nothing.
* **Audit.** Every action that changes something and every `invoke` is written to the audit log
  *before* it runs (outcome `started`) and completed afterwards (`ok`/`failed`); refused actions
  are logged as `refused`. If the entry cannot be written, the action does not run.

## Secrets

Config values that hold credentials are `SecretRef`s (`credman:`, `vault:`, `env:`); anything
else is rejected as a probable pasted secret. `scry_secrets::Secrets::resolve` reads them when an
integration needs them; a sealed or unreachable Vault fails only the references to Vault.
Resolved values are `SecretString`s (wiped on drop, no `Display`, redacted `Debug`); intermediate
buffers of the Credential Manager are wiped too (buffers inside the HTTP stack are not). `scry_net::Http` knows the
secrets of its connection and removes them from every error, together with the URL (query
parameters) of failed requests.

Credential fields of integrations are optional and go through `Secrets::resolve_field` (called as
`Ctx::credential` / `Ctx::credential_text`): empty reads the standard entry of the Credential
Manager, `vault:` the entry named after the reference (`<mount>/<path>/<FIELD>`, the rule shared
by the Latinum apps), a `credman:` name under the rule (`credman:apps/<path>/<FIELD>`,
`standard::credman_source`) that entry like a `vault:` reference to the same source; other
`credman:` names and `env:` resolve as before. Scry does not read Vault for these:
Castellan fills the entries. Only while a `vault:` entry is missing and `[vault]` is configured
does Scry read Vault itself (deprecated; a successful read is recorded in
`Secrets::legacy_reads`, which becomes a warning on the page "Diagnostics"); if that fails too,
`SecretError::VaultFallback` names the missing entry first (code `missing`, transient like
Vault's error). The standard paths are one table, `scry_config::standard::DEFAULTS`; the
schema's `x-standard` is filled from it when the schema is made (`json_schema`). Entry names
ignore case: fields with different Vault sources for one name, or the update token's name, are a
`standard::Conflict`; validation reports each field, `Secrets::for_config` refuses them
(`SecretError::Conflict`) and the app list leaves them out. `scry_secrets::app_list` writes the
app list `%LOCALAPPDATA%\Latinum\credentials\scry.json` (`Paths::credentials_dir`) at start and
after each applied reload (`reload::publish_app_list`, both under `reload_lock`), only when its
content changes and atomically (temporary file with a name per call, one more rename attempt);
over 128 entries or 64 KB it keeps the update token and leaves out the last other entries in
ordinal order, the same in both languages (`AppList::left_out`, a warning through
`scry_integrations::app_list_diagnostics`). The same list gives the rows of the settings area
"Credentials", and a hand-typed value is stored only under one of its names (user `latinum`).

## Status hub *(phase 4)*

Integrations that implement a status source report health entries (`ok`, `degraded`, `down`,
`unknown`). The hub polls each source on its own interval, debounces flapping, keeps a short
history and emits change events to the launcher and the tray; `scryctl status` asks for the
current state over the IPC channel.

## IPC

Same conventions as `tessera-ipc`: a named pipe per user and session
(`\\.\pipe\scry-<session>-<user SID>`), DACL limited to the user and `SYSTEM`, a medium
integrity label, remote clients rejected, the first instance only, and clients that check the
server's user and integrity before sending. One JSON document per line, one request per
connection. `app/src/ipc.rs` answers `ping`, `status`, `show`, `settings` and `reload` with the
same code paths as the tray and the launcher. Details: [scryctl › IPC](scryctl.md#ipc); the
Tessera bar: [tessera.md](tessera.md).

## AI

`scry-ai` starts the official command line programs (`claude -p`, `codex exec`) with the user's
own login and streams their output; Scry never reads, copies or stores their credentials.

1. The provider of `cc`/`cx`/`ai` only describes the question (an `ai.ask` action with tool and
   text); it cannot start anything. Enter in the launcher calls `ai_ask`.
2. `AiHub::ask` adds a conversation (the last eight are kept, in memory) and starts a task:
   `locate` finds the program, `args` builds the read-only argument vector, `run` starts it
   without a shell (stdin closed, no console window, a job object), reads stdout as JSON lines
   with limits and keeps the end of stderr. A new question to the same program cancels the
   running one.
3. The parser of the program turns lines into deltas, warnings, the session id and the final
   result; the hub forwards them as `ai-event`s to the launcher window only, which shows them in
   its answer view.
4. Follow-ups resume the program's session; copy and "open in terminal" take only the
   conversation number, the backend builds the text and the command line.

Details and the exact command lines: [AI tools](ai.md).

## Windows specifics

| Problem | Approach |
|---|---|
| Focus stealing rules | `SetForegroundWindow` after the hotkey; fallbacks: attach to the foreground thread's input, then an empty Alt key stroke. |
| Fullscreen games | `SHQueryUserNotificationState` plus a monitor-covering, caption-less foreground window; `general.fullscreen` decides. |
| Autostart | `HKCU\…\Run`, respecting the user's choice in `StartupApproved`. |
| Restart after an update | The MSI starts Scry with `--after-update`, possibly elevated (from the installation). Elevated and with that marker, Scry starts itself again through the desktop's Explorer (`IShellDispatch2::ShellExecute`, `scry_win::unelevated`) with `--autostart` and ends, before single instance, tray and IPC; on failure it keeps running and logs a warning. The decision is `scry_update::restart::restart_unelevated`. Not yet measured on Windows. |
| Multiple monitors / DPI | Opens on the monitor chosen by `general.position`, sized for its DPI. |
| App icon | The symbol S1 (crystal ball) as white lines on a transparent background, no tile, with a margin of a sixteenth of the size on every side (like every Latinum app icon); one icon for window, taskbar, tray and MSI. `scripts/make-icons.py` (Pillow, NumPy) writes `app/icons/*.png` and `icon.ico` (16 to 256 px). Small sizes get thicker lines: 1.5 px at 16 and 24 px, 2.5 px at 32 px, because Tauri takes the window and tray icon from the exe at the large icon size (32 px at 100 %) and Windows shrinks it to 16 px for title bar and tray. Being white, it is faint on a light taskbar. |
