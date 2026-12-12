# Configuration

Scry reads `%APPDATA%\Scry\scry.toml` (override the folder with `SCRY_CONFIG_DIR`). Every key is
optional; an empty or missing file gives the defaults below. A complete example is
[`examples/scry.example.toml`](../examples/scry.example.toml), the JSON schema for editors is
[`schema/scry.schema.json`](../schema/scry.schema.json).

Changes are picked up while Scry runs. Saving a file that is not valid TOML keeps the previous
configuration active and shows the error.

- [How mistakes are handled](#how-mistakes-are-handled)
- [Value types](#value-types)
- [`[general]`](#general)
- [`[appearance]`](#appearance)
- [`[search]`](#search)
- [`[actions]`](#actions)
- [`[vault]`](#vault)
- [`[providers.<id>]`](#providersid)
- [`[[integrations.<type>]]`](#integrationstype)
- [Secrets](#secrets)
- [TLS](#tls)

## How mistakes are handled

The file is parsed once; then every section and every integration entry is read on its own, so a
mistake only disables the part it is in:

| Problem | Effect | Severity |
|---|---|---|
| The file is not valid TOML | The previous configuration stays active (defaults at start-up) | error |
| A section has a wrong type, unknown key or invalid value | That section uses its defaults | error |
| In `[web]`, `[files]`, `[apps]` or `[obsidian]`: an unknown key, a wrong type or a broken list entry | Only that key or entry is left out; the rest of the section (exclusions, other engines) stays | warning (unknown key) or error |
| An integration entry is invalid (missing `url`, duplicate `name`, bad TLS fingerprint) | That entry is skipped | error |
| A value is out of range | It is clamped to the range | warning |
| An unknown top-level section | Ignored | warning |

Every message names the line and the key, e.g.
`error: line 12, integrations.services[1].url: only http:// and https:// URLs are supported; the entry "cloud" is skipped`.
Unknown keys get a "did you mean" suggestion when a known key is close, otherwise the list of
known keys. Messages never repeat a secret value: a number or a pasted credential in a secret
field is reported without quoting it.

## Value types

| Type | Form | Example |
|---|---|---|
| Duration | number with one unit `ms`, `s`, `m`, `h`, `d` | `"1500ms"`, `"30s"`, `"14d"` |
| Hotkey | modifiers and a key joined with `+` | `"Alt+Space"`, `"Ctrl+Shift+K"`, `"F13"` |
| Colour | `#rgb`, `#rrggbb`, `#rrggbbaa` | `"#7aa2f7"` |
| URL | `http://` or `https://`, no user name or password | `"https://pve.example.internal:8006"` |
| Secret reference | `credman:`, `vault:` or `env:`, see [Secrets](#secrets) | `"credman:scry/proxmox"` |
| Keyword | 1–16 characters without spaces or quotes | `"px"`, `"="` |

Hotkey keys: `A`–`Z`, `0`–`9`, `F1`–`F24`, `Space`, `Enter`, `Tab`, `Backquote` (`` ` ``),
`Minus`, `Equal`, `Comma`, `Period`, `Slash`, `Backslash`, `Semicolon`, `Quote`, `BracketLeft`,
`BracketRight`, `Insert`, `Delete`, `Home`, `End`, `PageUp`, `PageDown`, `Pause`, `ScrollLock`.
Modifiers: `Ctrl`, `Alt`, `Shift`, `Win`. A hotkey needs a modifier unless it is a function key.

## `[general]`

| Key | Default | Description |
|---|---|---|
| `language` | `"system"` | `"system"` (Windows display language), `"de"` or `"en"`. |
| `hotkey` | `"Alt+Space"` | Opens and closes the launcher. |
| `autostart` | `true` | Start Scry when signing in to Windows. |
| `hide_on_blur` | `true` | Hide the launcher when it loses the focus. |
| `position` | `"cursor-monitor"` | Monitor to open on: `"cursor-monitor"`, `"focused-monitor"`, `"primary"`. |
| `fullscreen` | `"ignore"` | While a fullscreen application is in front: `"ignore"` the hotkey, open on an `"other-monitor"`, or `"show"` anyway. |
| `log_level` | `"info"` | Log filter: comma-separated `level` or `target=level` directives with `trace`, `debug`, `info`, `warn`, `error`, `off` (e.g. `"scry_core=debug,info"`). An invalid filter falls back to `"info"` with a warning. `SCRY_LOG` overrides it. |

## `[appearance]`

| Key | Default | Range | Description |
|---|---|---|---|
| `theme` | `"system"` | | `"system"`, `"dark"`, `"light"`. |
| `accent` | white (black in the light theme) | colour | Accent colour. Unset: the monochrome default of the shared Latinum look. |
| `backdrop` | `"mica"` | | `"none"`, `"mica"`, `"acrylic"`, `"blur"`. |
| `width` | `760` | 480–1600 | Width in logical pixels. |
| `visible_results` | `8` | 3–20 | Rows without scrolling; also the height of the preview and of an AI answer. Fewer when the monitor's work area is too small. |
| `font_scale` | `1.0` | 0.8–1.5 | Text scale. |
| `animations` | `true` | | Short transitions inside the windows (selection, action panel); also follows the Windows animation setting. |
| `status_line` | `true` | | Homelab health line under the search box. |
| `preview` | `true` | | Preview panel when the window is wide enough. |

## `[search]`

| Key | Default | Range | Description |
|---|---|---|---|
| `timeout` | `"1500ms"` | 100ms–30s | Time a provider has to answer; later results are dropped and the provider shows "timed out". It is also the time limit of an Everything query (sending it and waiting for the answer together), so Everything is never kept busy with an answer nobody would see. |
| `remote_debounce` | `"120ms"` | 0–1s | Pause after the last keystroke before remote systems are asked. |
| `max_results` | `100` | 10–500 | Results kept per query. |
| `frecency` | `true` | | Rank by how often and how recently a result was chosen. |
| `frecency_half_life` | `"14d"` | 1d–365d | Age at which a past choice counts half. |
| `recent` | `true` | | The empty launcher lists recently used results. Off: it stays empty; the history for the ranking stays (`> Clear history` deletes it). |
| `fallback` | `"g"` | keyword | Providers with this keyword are asked with the whole input when nothing matched; `""` disables it. |

### Keywords

A keyword limits a search to the providers that own it. Word keywords (`px`, `ha`) activate when
followed by a space: `px web` searches Proxmox for "web", `px ` lists everything, `px` alone is an
ordinary search. Symbol keywords (`=`, `>`) activate immediately: `=2*21`. Two providers may
share a keyword (a warning tells you); both take part.

### Ranking

`score = (0.7 · match + 0.3 · frecency) · weight`. *match* is the fuzzy match of the query words
(in any order, case and accents ignored) against the title, the result's own keywords (aliases, IP
addresses) and the subtitle, with bonuses for exact and prefix matches. *frecency* grows with
every choice and halves every `frecency_half_life`; a result chosen after typing a query that
starts like the current one (or that the current one starts with) counts five times as much. *weight* is the provider weight.

## `[actions]`

| Key | Default | Description |
|---|---|---|
| `confirm` | `"dangerous"` | Which actions ask first: `"dangerous"` (stop, reboot, delete), `"changes"` (also start, deploy, toggle) or `"never"` (warning). |
| `audit_log` | `true` | Record every action that changes a system: time, result, action, outcome. The entry is written before the action runs and completed afterwards; if it cannot be written, the action does not run. |
| `audit_retention` | `"90d"` | 1d–3650d. |

Risk levels: *safe* (open, copy), *change* (easy to undo), *dangerous* (interrupts or destroys).
Integrations in `mode = "read-only"` (or providers with `[providers.<id>] mode = "read-only"`)
never offer anything but safe actions, and the engine refuses them even if asked directly.
Confirmation is a second, explicit step in the launcher; it applies only to the action that
asked for it and expires after two minutes. Results of remote systems may only open web
addresses (`http`, `https`); they cannot start programs or open local files.

## `[vault]`

Optional and **deprecated** (a transition). Scry reads `vault:` references from the Windows
Credential Manager, from the entries Castellan fills from Vault (see [Secrets](#secrets)). Only
while such an entry is missing does Scry read Vault itself through this section; each reference
read that way is listed as a warning on the page "Diagnostics". If Vault fails as well (no
permission, sealed, unusable settings), the message names the missing entry and Castellan first
and Vault's reason after it. Standard entries (empty fields) never go to Vault directly. Without this section a missing entry fails with a clear message, and
everything else keeps working.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of Vault. `http://` to another machine is accepted with a warning: the token would travel unencrypted. |
| `auth` | `"token"` | `"token"` or `"approle"`. |
| `token` | | Secret reference to a Vault token (`auth = "token"`). Not a `vault:` reference. |
| `role_id` | | AppRole role id (`auth = "approle"`). |
| `secret_id` | | Secret reference to the AppRole secret id. Not a `vault:` reference. |
| `approle_mount` | `"approle"` | Mount path of the AppRole method; nested mounts like `"team/approle"` work. |
| `namespace` | | Vault Enterprise namespace. |
| `cache_ttl` | `"10m"` | 0s–24h. How long read secrets stay in memory. |
| `timeout` | `"10s"` | 1s–60s. |
| `tls` | | See [TLS](#tls). |

A sealed Vault (after every restart, unless auto-unseal is set up) makes only the references to
Vault fail ("Vault is sealed"); they work again as soon as it is unsealed.

## `[web]`

Web search shortcuts. The list replaces the built-in one (`g` Google, `ddg` DuckDuckGo, `gh`
GitHub, `yt` YouTube, `wiki` Wikipedia, `maps` Google Maps); `engines = []` switches web search
off.

```toml
[[web.engines]]
keyword = "ddg"
name = "DuckDuckGo"
url = "https://duckduckgo.com/?q={query}"
global = true
```

| Key | Description |
|---|---|
| `keyword` | Required. Letters, digits, `-`, `_` or a symbol; unique among the engines. |
| `name` | Required. Shown in results. |
| `url` | Required. `http(s)://` address with `{query}` where the search text goes. |
| `global` | `false`. Also offer the engine at the end of searches without a keyword. |

An engine with a mistake (missing `{query}`, another scheme, a keyword used twice, a missing
`name`) is skipped with an error; the others work, and the built-in engines do not come back.

## `[files]`

File search through Everything.

| Key | Default | Description |
|---|---|---|
| `everything` | found automatically | Path of `Everything.exe`, to start it when it is not running. |
| `instance` | unset | Name of the Everything instance (its `-instance` option). Unset: the default instance, and Everything 1.5's `"1.5a"`. |
| `exclude` | `[]` | Folders whose files are left out (prefix match, e.g. `"C:\\Windows"`). |
| `preview_text` | `true` | Show the beginning of small text files in the preview. |

## `[apps]`

| Key | Default | Description |
|---|---|---|
| `extra_folders` | `[]` | More folders with shortcuts (`.lnk`, `.url`) or programs (`.exe`). |
| `exclude` | `[]` | Applications whose name contains one of these texts are left out (uninstallers of other programs and read-me files always are). |

## `[obsidian]`

| Key | Default | Description |
|---|---|---|
| `auto_detect` | `true` | Use the vaults Obsidian knows (from `%APPDATA%\obsidian\obsidian.json`). |
| `vaults` | `[]` | More vaults: `[[obsidian.vaults]]` with `path` (a full path, also `'\\server\share\Notes'`) and optionally `name` (the folder name otherwise). A folder that cannot be reached is tried again every minute; the search names it meanwhile. |
| `full_text` | `true` | Search the text of notes too, not only titles, aliases and tags. |
| `exclude_folders` | `[]` | Folders inside a vault to leave out (`.obsidian` and `.trash` always are). |

Notes larger than 2 MB are not indexed; a vault is indexed up to 50 000 notes.

## `[ai]`

Questions to Claude Code (`cc`) and Codex (`cx`) through their own command line programs and
logins; `ai` asks the default one. Nothing is sent before Enter. What is sent, the tool policy
and the sessions are described in [AI tools](ai.md).

| Key | Default | Description |
|---|---|---|
| `enabled` | `true` | Offer the AI keywords in the launcher. |
| `default_tool` | `"claude"` | `"claude"` or `"codex"`: the program `ai` asks. If it is switched off, `ai` asks the other one (warning). |
| `timeout` | `"5m"` | Time an answer may take (10s–60m); then the program is ended. |
| `working_dir` | – | Folder the programs run in (a full path that exists); unset: an empty folder `ai` in Scry's data folder, created when needed. A folder of your own is not empty: project files of the programs in it (such as `AGENTS.md`, `.codex\`, `.claude\`) apply to the questions. A conversation keeps the folder of its first question. |
| `keep_sessions` | `true` | Let the programs keep their sessions, so follow-ups continue them and "Open in terminal" resumes them. `false`: Claude Code gets `--no-session-persistence`, Codex `--ephemeral`; follow-ups send the earlier exchange along. |
| `codex_read_files` | `false` | Let Codex read files: it gets its shell in the read-only sandbox. **It can then read any file your account can read, including keys and other programs' credential files, and sends what it reads to the provider.** Off, Scry switches Codex's command and file tools off and ends a run at once if Codex still starts a command or a file change (see [AI tools](ai.md)). |

`[ai.claude]` and `[ai.codex]`:

| Key | Default | Description |
|---|---|---|
| `enabled` | `true` | Offer this program (`cc`, `cx`). |
| `path` | – | Full path of `claude.exe` / `codex.exe`; unset: looked for on `PATH` (for Codex also the native program behind an npm shim). A path that is not an `.exe` is reported; scripts (`.cmd`, `.bat`, `.ps1`) are never started. A relative path is ignored. |
| `model` | – | Passed as `--model` (Claude Code) or `-m` (Codex); unset: the program's own choice. Letters, digits and `- _ . : / [ ]`, not starting with `-`; anything else is ignored with a warning. |

```toml
[ai]
default_tool = "codex"
timeout = "10m"

[ai.claude]
path = 'C:\Users\me\.local\bin\claude.exe'
```

## `[update]`

Automatic updates from Scry's releases on GitHub (see [installation](installation.md#automatic-updates)).
Scry looks every `interval_hours` after the last successful check (remembered across restarts),
never earlier than a minute after the start, tells you once per version (notification and tray
entry) and installs only after you confirm.

| Key | Default | Description |
|---|---|---|
| `enabled` | `true` | Look for new versions automatically. "Check now" on the settings page works either way. |
| `channel` | `"stable"` | `"stable"`: releases only; `"prerelease"`: also prereleases (`-rc.1`, …). |
| `interval_hours` | `6` | Hours between two checks (1–720; a value outside is clamped, warning). After a failed check, Scry tries again after 2 minutes, doubling up to 6 hours. |

```toml
[update]
channel = "prerelease"
interval_hours = 24
```

## `[providers.<id>]`

Overrides for one provider, e.g. `[providers.files]`.

| Key | Range | Description |
|---|---|---|
| `enabled` | | `false` switches the provider off. |
| `keyword` | keyword | Replaces the provider's keyword. |
| `global` | | Take part in searches without a keyword. |
| `weight` | 0.1–3.0 | Ranking weight, 1.0 is neutral. |
| `max_results` | 1–200 | Results per query (default 30). |
| `mode` | | `"read-only"` forces read-only for this provider; `"full"` cannot lift a read-only mode the provider or its integration entry sets. |

## `[[integrations.<type>]]`

Each homelab system type is an array of tables; write one `[[integrations.<type>]]` block per
instance. Every entry has these common keys:

| Key | Default | Description |
|---|---|---|
| `name` | required | Unique per type; letters, digits, spaces, `-`, `_`, `.` (max. 64). Shown in results. |
| `enabled` | `true` | Keep the entry without using it. |
| `keyword` | type default | Keyword for this instance. |
| `mode` | `"full"` | `"full"` or `"read-only"`. |
| `poll_interval` | type default | 10s–1d. Status polling. |
| `timeout` | type default | 1s–120s. Request timeout; when set, also the time a connection may take to be established, at most 10 s (otherwise 4 s). |
| `tls` | | See [TLS](#tls). |

### `services`

Web applications to open from the launcher, with an optional health check. Keyword `web`; the
health check is polled every 60 s and times out after 8 s (no retries). All entries form one
search source: its keyword is set under `[providers.services]`, and a `keyword` on an entry is
ignored with a warning.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address to open. |
| `description` | | Shown under the title. |
| `aliases` | `[]` | Additional search terms. |
| `tags` | `[]` | Free tags for grouping and filtering. |
| `icon` | | Address of an image (`https://`; fetched by Scry for the launcher, which loads no image from the network itself). Anything else is ignored with a warning; the globe is shown. |
| `health.enabled` | `true` | Check the service in the status hub. |
| `health.path` | `"/"` | Path of the check, relative to `url`. |
| `health.expect_status` | 200–399 | Status codes that count as healthy; when set, they replace the range. |

The types below are described with examples and the rights their credentials need in
[Homelab integrations](integrations.md). Unless noted (like `services` above), the status is
polled every 30 s and a request times out after 10 s.

### `proxmox`

A Proxmox VE cluster or single node. Keyword `px`.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of the web interface, e.g. `https://pve.example.internal:8006`. |
| `token_id` | standard | API token id `user@realm!tokenname`; empty reads the standard entry. |
| `token_secret` | standard | Secret reference of the token; empty reads the standard entry. |
| `include_templates` | `false` | Also list VM and container templates. |

### `pbs`

A Proxmox Backup Server. Keyword `pbs`; polled every 60 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://pbs.example.internal:8007`. |
| `token_id` | standard | API token id `user@realm!tokenname`; empty reads the standard entry. |
| `token_secret` | standard | Secret reference of the token; empty reads the standard entry. |
| `datastores` | `[]` | Datastores to show; all when empty. |
| `max_backup_age` | `"26h"` | 1h–30d. A backup group whose newest snapshot is older is overdue. |

### `komodo`

A Komodo core. Keyword `ko`.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://komodo.example.internal`. |
| `api_key` | standard | Secret reference of the API key; empty reads the standard entry. |
| `api_secret` | standard | Secret reference of the API secret; empty reads the standard entry. |

### `docker`

A Docker host through a read-only socket proxy. Keyword `dk`; timeout 8 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of the socket proxy, e.g. `http://docker-01.example.internal:2375`. Plain `http://` to another machine is warned about. |
| `logs_url` | | Page with a container's logs, with `{name}`, `{id}` or `{short_id}`, e.g. a Dozzle address. |

### `glances`

A host running Glances in web server mode (REST API v4). Keyword `gl`; timeout 8 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `http://nas.example.internal:61208`. |
| `username` | | User name, if Glances runs with a password. |
| `password` | | Secret reference of the password; only together with `username`. |
| `cpu_warn` | `90` | 1–100. CPU load in percent from which the host is degraded. |
| `memory_warn` | `90` | 1–100. Memory use in percent from which the host is degraded. |
| `disk_warn` | `90` | 1–100. Use of a file system in percent from which it is degraded. |

### `kubernetes`

A Kubernetes cluster (k3s, …) through its API server. Keyword `k8s`. No kubeconfig is read; a
cluster CA goes into `tls.ca_file`.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of the API server, e.g. `https://k3s.example.internal:6443`. |
| `token` | standard | Secret reference of a service account's bearer token; empty reads the standard entry. |
| `namespaces` | `[]` | Namespaces to show; all when empty. Empty names are ignored (warning). |

### `argocd`

An Argo CD instance. Keyword `argo`.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://argocd.example.internal`. |
| `token` | standard | Secret reference of an API token (account with the `apiKey` capability); empty reads the standard entry. |

### `homeassistant`

A Home Assistant instance. Keyword `ha`.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://ha.example.internal:8123`. |
| `token` | standard | Secret reference of a long-lived access token. Area names need an administrator's token; empty reads the standard entry. |
| `domains` | common ones | Entity domains to search (`light`, `switch`, `climate`, …); lower-case letters, digits, `_` and `-`. Empty: light, switch, fan, cover, climate, media_player, scene, script, automation, input_boolean, lock, vacuum. |
| `status_entities` | `[]` | Entity IDs whose state is part of the status, e.g. `binary_sensor.nas_online`. |

### `opnsense`

An OPNsense firewall. Keyword `fw`; polled every 60 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of the web interface, e.g. `https://fw.example.internal`. |
| `api_key` | standard | Secret reference of the API key; empty reads the standard entry. |
| `api_secret` | standard | Secret reference of the API secret; empty reads the standard entry. |

### `unifi`

A UniFi Network application on a UniFi OS console. Keyword `unifi`; polled every 60 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of the console, e.g. `https://unifi.example.internal`. |
| `api_key` | standard | Secret reference of an Integration API key; empty reads the standard entry. |
| `site` | `"default"` | Site whose devices and clients are shown: internal reference, name or ID. |

### `synology`

A Synology NAS through the DSM Web API. Keyword `nas`; polled every 60 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of DSM, e.g. `https://nas.example.internal:5001`. |
| `username` | standard | A DSM account without two-factor sign-in; volumes and drives need an administrator. Empty reads the standard entry. |
| `password` | standard | Secret reference of its password; empty reads the standard entry. |

### `vault`

The seal state of a HashiCorp Vault server (no token needed). Keyword `vault`; timeout 5 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://vault.example.internal:8200`. |

### `authentik`

An authentik instance. Keyword `auth`; polled every 60 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://auth.example.internal`. |
| `token` | standard | Secret reference of an API token of a user who may view applications and outposts; empty reads the standard entry. |

### `uptime_kuma`

An Uptime Kuma instance, read through its public status pages (no credentials). Keyword `kuma`;
polled every 60 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://status.example.internal`. |
| `status_pages` | required | Slugs of the status pages (the last part of `/status/<slug>`); at least one; lower-case letters, digits, `_` and `-`. |

### `traefik`

A Traefik instance through its API. Keyword `traefik`; polled every 60 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address of the API and dashboard, e.g. `https://traefik.example.internal`. |
| `username` | | User name, if the API is behind basic authentication. |
| `password` | | Secret reference of the password; only together with `username`. |
| `entry_points` | `[]` | Entry points whose routers are listed, e.g. `websecure`; all when empty. Empty names are ignored (warning). |

### `gitea`

A Gitea or Forgejo server. Keyword `git`; polled every 120 s.

| Key | Default | Description |
|---|---|---|
| `url` | required | Address, e.g. `https://git.example.internal`. |
| `token` | standard | Secret reference of an access token with the scope `repository: Read`; empty reads the standard entry. |
| `owners` | `[]` | Users or organisations whose repositories are listed; all the token sees when empty. Empty names are ignored (warning). |

### `github`

GitHub or a GitHub Enterprise Server. Keyword `ghub` (`gh` is the GitHub web search); polled
every 300 s.

| Key | Default | Description |
|---|---|---|
| `url` | github.com | API address of a GitHub Enterprise Server, e.g. `https://ghe.example.internal/api/v3`. |
| `token` | standard | Secret reference of a fine-grained token (Metadata and Actions: Read) or a classic one (`repo`); empty reads the standard entry, the Latinum token `apps/extern/github/latinum-releases-read#TOKEN` (without `owners` Scry lists the repositories that token reaches; the status needs Actions: Read on it). |
| `owners` | `[]` | Users or organisations whose repositories are listed; all the token may access when empty. Empty names are ignored (warning). |

### `twitch`

The channels a Twitch account follows that are live now. Keyword `tw`; not polled (no status).
The sign-in is not part of the file: the settings window signs in and keeps the token in the
Credential Manager under `scry/twitch/<name>` ([Twitch](integrations.md#twitch-twitch)).
`poll_interval`, `mode` and `tls` are ignored (with a warning): nothing is polled, nothing
changed, and Twitch's public addresses are always verified against the Windows certificate
store.

| Key | Default | Description |
|---|---|---|
| `client_id` | standard | Client ID of an application of your own on dev.twitch.tv (client type "Public"); letters and digits. Empty reads the standard entry `apps/windows/scry/oauth/CLIENT_ID` (Vault `apps/windows/scry/oauth#CLIENT_ID`). |
| `open_with` | `"browser"` | What Enter (and Alt+1–9) opens: `"browser"`, `"streamlink"` or `"cavea"` (the browser while the program is not found). |
| `ctrl_enter` | unset | What Ctrl+Enter opens, same values; unset: the second action of the list. |
| `shift_enter` | unset | What Shift+Enter opens, same values; unset: the third action of the list. |
| `click` | unset | What a click on the result opens, same values; unset: the same as Enter. |
| `middle_click` | unset | What a middle click opens, same values; unset: nothing. |
| `chat` | `"none"` | Chat opened with the channel: `"none"`, `"browser"` (Twitch's chat window) or `"chatterino"`; never with Cavea, which shows it itself. |
| `streamlink` | found | Full path of `streamlink.exe` for "Open in Streamlink"; on PATH or in its install folder when unset. |
| `cavea` | found | Full path of `Cavea.exe` for "Open in Cavea"; on PATH or in its install folder when unset. |
| `chatterino` | found | Full path of `chatterino.exe`; on PATH or in its install folder when unset. |

A way set to the same player as Enter runs Enter's action (chat included); another player opens
only the channel there.

## Secrets

Credentials never appear in `scry.toml`. A credential field of an integration is either left
empty (the standard) or holds a reference:

| Field | Source |
|---|---|
| empty | **Standard:** the entry of the Windows Credential Manager named after the integration's standard path in Vault (table in [Homelab integrations](integrations.md#standard-paths-of-the-credentials)), e.g. `apps/server/proxmox/api-scry/TOKEN_SECRET`. Part of the app list. A type without a standard (Glances, Traefik) needs a reference. |
| `vault:<mount>/<path>#<field>` | **Own path:** the Credential Manager entry `<mount>/<path>/<field>`, which Castellan fills from exactly this Vault path. Part of the app list. `vault:apps/server/proxmox/api-scry#TOKEN_SECRET` and `vault:apps/data/server/proxmox/api-scry#TOKEN_SECRET` mean the same. Mount, path and field may only contain letters, digits, `_`, `.` and `-`; the entry name has at most 256 characters. |
| `credman:apps/<path>/<FIELD>` | A name that **follows the rule** (first part exactly `apps`, at least three parts, each as for `vault:`) counts as `vault:apps/<path>#<FIELD>`: Castellan fills it, and it is part of the app list. The standard entry written this way counts as the standard. Any other name under `apps/` (another case, too few parts, or the Vault source `apps/<path>#<FIELD>` as the empty field shows it) is an error that names both forms that work: it would name an entry nobody fills. |
| `credman:<name>` | Any other generic credential `<name>`, kept by hand: in the settings window (page "Credentials", own entries `scry/…`), with `scryctl secrets set <name>` ([scryctl](scryctl.md)), or with `cmdkey /generic:<name> /user:scry /pass`. Not part of the app list. |
| `env:<NAME>` | Environment variable of the Scry process. Not part of the app list. |

**The shared rule (all Latinum apps).** Entry name = `<mount>/<path>/<FIELD>`, user name
`latinum`, the value in the password field as UTF-16LE (read: UTF-16LE or UTF-8, a line break at
the end is removed). Several apps that use the same Vault field read the same entry. The update
token keeps its name `latinum/github/releases` (Vault `apps/extern/github/latinum-releases-read#TOKEN`).

Entry names ignore case, as in Windows. Fields whose entries differ only in case but name
different Vault sources (`vault:apps/server/team/api-scry#TOKEN` and
`vault:apps/server/Team/api-scry#TOKEN`, or a Kubernetes instance `Gitea` next to the Gitea
standard), or a field whose entry is `latinum/github/releases`, are a conflict: the entry could
hold the value of either source, so none of these fields is read (error "conflict"), the entry is
not in the app list, and the configuration reports an error at each field
(`credential-entry-conflict`, `credential-entry-reserved`; the settings window does not save a
new one). The same source written the same way is one entry for all its fields.

**App list.** Scry writes the entries it reads under this rule to
`%LOCALAPPDATA%\Latinum\credentials\scry.json` (format 1: `app`, `displayName` and
`credentials` with `target`, `mount`, `path`, `field` and `purpose`, sorted by `target` in
ordinal order, at most 128 entries and 64 KB): every empty field with a standard, every
`vault:` reference and every `credman:` name under the rule of the enabled integrations (a Glances or Traefik password only together with
`username`, since only then is it read), and always the update token. Over the limits, the update
token stays and the last other entries in ordinal order are left out until the list fits in
both languages; they are named in a warning on the page "Diagnostics" (`app-list-truncated`).
It is written at start and after each reload of the configuration, only when its content
changes, and atomically (a temporary file of its own, then a rename, tried once more after a
short pause while another program holds the file); a failure is only logged and the next start
or reload writes again. Castellan reads every app list and fills the entries from Vault. Without
Castellan, the settings page "Credentials" shows which entries are missing and stores a value by
hand.

A missing entry is named with its source: "The entry "apps/server/proxmox/api-scry/TOKEN_SECRET"
is missing from the Windows Credential Manager. Castellan creates it from Vault
(apps/server/proxmox/api-scry#TOKEN_SECRET); without Castellan, store it by hand under Settings ›
Credentials." Scry itself reads Vault only as the transition described under [`[vault]`](#vault).

Anything else is rejected, so a pasted token never ends up in the file by accident ("this looks
like a secret written directly into the configuration"). Resolved secrets are held in memory only
as long as needed and are wiped when dropped. Every HTTP client knows the secrets of its
connection and removes them from its error messages, together with the address of the failed
request (query parameters often carry API keys), so they do not reach logs or the launcher.

## TLS

Every connection (`[vault]`, each integration entry) accepts a `tls` table:

| Key | Description |
|---|---|
| `ca_file` | PEM file with additional CA certificates (e.g. an internal CA). The Windows certificate store is always trusted too. |
| `fingerprint_sha256` | Trust exactly the certificate with this SHA-256 fingerprint (hex, colons optional), also when it is self-signed or issued for an IP address. Typical for Proxmox, OPNsense or a NAS reached by IP. The settings window can read the fingerprint from the server. |
| `insecure_skip_verify` | Accept any certificate. Insecure (warning); prefer `fingerprint_sha256`. |

A certificate the Windows store does not trust is reported as such, with the fingerprint the
server presented when a pin does not match. Note: for an unknown root, Windows may first try to
download it (automatic root certificate update). Without internet access that can take several
seconds before the error appears.
