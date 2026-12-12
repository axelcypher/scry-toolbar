# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). The section of a version is the text of its GitHub release.

## [Unreleased]

## [0.2.1] - 2026-12-12

### Changed

- **Settings window laid out like Castellan:** no Windows caption any more; the sidebar starts
  with Scry's mark and name (its head moves the window), the page column with a strip that moves
  the window and holds the window buttons (close turns red under the pointer). Closing still asks
  first with unsaved changes. Snap layouts on the maximize button are not offered.
- **App icon:** white line symbol on a transparent background, without the dark tile (window,
  taskbar, tray, installer).
- **Release notes:** the GitHub release text is the section of this changelog.

## [0.2.0] - 2026-12-12

### Added

- **Credentials: GitHub standard, credman names under the rule:** new test: every field an
  integration reads under the rule (empty, `vault:`, `credman:` under the rule) and the update
  token are in the app list with the same entry and Vault source; the integrations read exactly
  the fields of the standard table.
- **Twitch: Cavea, a setting for each way to open, Client ID from Vault:**
  - New player **Cavea** next to the browser and Streamlink: *Open in Cavea* starts
    `Cavea.exe --kanal <channel>` (a running Cavea takes the channel over), and Enter can open
    Cavea. With Cavea no second chat is opened; Cavea shows it itself. `Cavea.exe` is found on
    PATH or in its install folder, or set in `cavea`.
  - Each way to open a channel has its own setting: `ctrl_enter`, `shift_enter`, `click` and
    `middle_click` (browser, Streamlink or Cavea). The launcher runs what a result names for a
    click, a middle click and Ctrl/Shift+Enter (`Item.gestures`); without it the defaults stay
    (click like Enter, Ctrl/Shift+Enter the second/third action, middle click nothing).
  - `client_id` may stay empty (or blank): Scry then reads the standard entry
    `apps/windows/scry/oauth/CLIENT_ID`, which Castellan fills from Vault
    (`apps/windows/scry/oauth#CLIENT_ID`), for every request. A value there that is no Client ID
    is never sent; the error names the entry.
  - A sign-in remembers its Client ID. With another one, Scry does not renew it (which would use
    up the sign-in) and asks to sign in again or to restore the earlier Client ID.
- **Credentials from standard paths through the Windows Credential Manager:**
  - Credential fields of integrations may stay empty: Scry then reads the standard entry of the
    Windows Credential Manager under the rule shared by the Latinum apps
    (`<mount>/<path>/<FIELD>`, e.g. `apps/server/proxmox/api-scry/TOKEN_SECRET`); the standard
    paths are one table in `scry_config::standard` (Proxmox VE, PBS, Komodo, Kubernetes, Argo CD,
    Home Assistant, OPNsense, UniFi, Synology, authentik, Gitea, GitHub). `token_id` and the
    Synology `username` are optional the same way; their checks apply only to a value that is
    set.
  - Entry names ignore case: fields whose entries differ only in case but name different Vault
    sources, or that name the update token's entry, are a conflict. None of them is read or
    listed, and the configuration reports an error at each field.
  - App list `%LOCALAPPDATA%\Latinum\credentials\scry.json` for Castellan (format 1, sorted
    ordinally by `target`): the entries Scry reads plus the update token (Glances and Traefik
    passwords only with a user name), written at start and after each reload (under one lock)
    when its content changes, atomically, with one more attempt if the file is held. Over 128
    entries or 64 KB the update token stays and the last other entries are left out, named under
    Diagnostics.
  - Settings: new area *Credentials* at the top of the page of the same name (rows with purpose,
    entry, Vault source, state Present/Missing, *Store value…* with user `latinum`, *Check
    again*); empty credential fields show "Default: <Vault source>" as placeholder (schema
    extension `x-standard`). Scry writes entries outside `scry/` only for names of its own current
    app list.
- **Branches, test builds and releases:**
  - Development on `dev`, releases through a pull request `dev` → `main` (merge commit); the rule
    for when a release is due and which version it gets is in `docs/releasing.md`.
  - Every push on `dev` builds a test build (`.github/workflows/testbuild.yml`):
    `Scry-X.Y.Z.N-windows-x64.msi` with the build number N = `git rev-list --count HEAD`, kept as
    an artifact for 14 days and copied into the build folder on helen (`vars.TESTBUILD_DIR`).
  - Every push on `main` releases `vX.Y.Z` when the tag is missing: checks, builds, sets the tag
    and publishes the assets the updater expects; the build number of a merge commit is that of
    the `dev` commit (`HEAD^2`). A tag pushed by hand and the run by hand still work.
  - CI runs on pushes on `main` and `dev`, on every pull request and by hand; pull requests into
    `main` get a release check (source `dev`, equal versions greater than every tag, tag missing,
    changelog section), in `scripts/release-check.mjs` with its tests. Dependabot targets `dev`.
  - Scry shows its version as `X.Y.Z (build N)` (settings *About* and *Updates*,
    `scryctl --version`, `scryctl ping`, the log line at the start); a local build shows `X.Y.Z`.
    The build number is embedded at build time (`SCRY_BUILD_NUMBER`, `scry_common::version`), the
    IPC answer to `ping` carries it as the optional field `build`, and the user interface gets it
    as `version_label`. The updater still compares the SemVer version only.
- **Automatic updates:**
  - New crate `scry-update`, after Tessera's updater: Scry looks for a new release on GitHub every
    `update.interval_hours` (default 6) after the last check, at the earliest a minute after the
    start, announces a version once (Windows notification, tray entry *Install update x.y.z …*,
    tooltip) and installs it only after confirmation: download, SHA-256 check against
    `SHA256SUMS.txt`, `msiexec /passive`; the installer closes Scry and starts it again in the
    tray.
  - Private repository: an optional token from the Credential Manager entry
    `latinum/github/releases`, sent only to `api.github.com`; downloads follow GitHub's redirect
    to its storage hosts without the token. German errors for a missing, invalid or unauthorised
    token and for GitHub's rate limit.
  - Settings page *Updates*: quick choice Off / Releases / Prereleases, status card (installed
    and found version, progress, last error, access line with the `cmdkey` command, "Check now",
    "Install …", release page), check interval, and a confirmation with the release notes.
  - Copies not installed with the MSI (and an elevated Scry) only point to the release page; page
    and tray then say *x.y.z on the release page …* instead of *Install …*.
  - After an update, a Scry the installer started elevated (`--after-update`) starts itself again
    through Explorer with the user's normal rights, before tray and IPC; on failure it keeps
    running and logs a warning (still to be measured on Windows).
  - Exit code 3010: the page says that Windows must be restarted to finish the installation, and
    the version is not offered again until Windows was started again (also after a restart of
    Scry alone).
  - New configuration section `[update]` (`enabled`, `channel`, `interval_hours`).
- **Recently used can be switched off:** `search.recent` (settings, *Search*: "Show recently
  used", default on): off, the empty launcher stays empty.
- **Twitch: what Enter does, and a chat with it:** `open_with` ("browser" or "streamlink") sets
  what Enter does; `chat` ("none", "browser", "chatterino") opens a chat with the channel.
  Chatterino is started with `--activate t:<channel>`; when it runs already, its window comes to
  the front and the channel name goes to the clipboard (it takes no channel from outside). Both
  are chosen in the Twitch card; `chatterino.exe` is found by itself.
- **PowerShell and cmd in Warp:** new sources `powershell` (keyword `ps`) and `cmd` (keyword
  `cmd`): the rest of the input runs as a command in a new tab of Warp (or Warp Preview), through
  a tab config removed half a minute later and `warp://tab_config/<name>`; cmd commands go through
  `cmd.exe /d /s /c '<command>'`, which hands quotes, `^`, `|`, `&` and `%VAR%` to cmd as typed.
  One result per command (id from the command); single-line commands without control characters
  or `{{`, refused ones say why; hidden in read-only mode, recorded in the audit log, not
  remembered as recent.
- **Twitch:**
  - New integration `[[integrations.twitch]]` (keyword `tw`): the followed channels that are
    live, with category, title, viewers and profile picture. Enter opens the channel; further
    actions open its chat, copy its address and, when Streamlink is installed, play it in
    Streamlink.
  - Sign-in from the settings window with a code confirmed on twitch.tv (device code flow, scope
    `user:read:follows` only); the token is kept and renewed in the Credential Manager
    (`scry/twitch/<name>`), sign-out revokes it.
- **Settings window polish:** `ui/preview/`: the settings window in a plain browser with test
  data, for screenshots.
- **Phase 7 – Status IPC and release:**
  - `scry-ipc`: a named pipe per user and session (`\\.\pipe\scry-<session>-<user SID>`) with a
    DACL for the user and `SYSTEM`, a medium integrity label, remote clients rejected and the
    first instance only; clients check the server's user and integrity before sending. One JSON
    line per request (64 KiB) and answer (1 MiB), one request per connection, 5 s to send it, at
    most 8 connections at once. Requests: `ping`, `status`, `show`, `settings`, `reload`.
  - `scry.exe` serves the pipe (`app/src/ipc.rs`) with the code paths of the tray and the
    launcher; the status answer adds a short form for status bars.
  - `scryctl` (`crates/cli`): `show`, `settings`, `reload`, `status [--json|--bar]`, `ping`,
    `secrets list|set|delete` (directly in the Credential Manager, only `scry/…`, the value typed
    without echo or piped) and `config check`; exit code 3 when Scry is not running.
  - Tessera bar: a `custom` widget runs `scryctl status --bar` ([docs/tessera.md](docs/tessera.md)).
  - Installer: `scripts/release.ps1` builds the MSI with `scryctl` and puts the install folder on
    `PATH`; `packaging/sign.ps1` signs the programs and the MSI when a certificate is given;
    `.github/workflows/release.yml` checks, builds and publishes a tagged release.
- **Phase 6 – AI:**
  - `scry-ai`: Claude Code and Codex through their official command line programs with the user's
    own login. Finds `claude.exe`/`codex.exe` (configured path, `PATH`, the native `codex.exe`
    behind an npm shim; scripts are never started), runs a question without a shell (stdin
    closed, empty working folder, time limit, bounded output, the whole process tree ended on
    cancel), parses the JSON lines of both programs defensively, keeps conversations in memory
    only and continues them through the programs' sessions (`--resume`, `exec resume`). Tool
    policy: Claude Code with web search only and no MCP servers, Codex in its read-only sandbox
    without the user's `config.toml`.
  - Launcher: keywords `cc`, `cx` and `ai`; Enter opens the answer view (streamed, sanitised
    Markdown, follow-ups, copy answer or conversation, open in terminal, new question; Esc
    cancels, a second Esc goes back). Answers keep running while the launcher is hidden.
  - App: commands `ai_ask`, `ai_follow_up`, `ai_cancel`, `ai_conversation`, `ai_copy`,
    `ai_open_terminal` for the launcher, `ai_check` for the settings window only.
  - `scry-win`: job objects with kill-on-close (`ProcessTree`).
  - `scry-config`: `[ai]`, `[ai.claude]`, `[ai.codex]` with validation.
  - Settings: page "AI" with what was found (path, version) and the settings.
  - Docs: `docs/ai.md`, `[ai]` in `docs/configuration.md`, "AI tools" in `SECURITY.md`.
- **Phase 5 – Network, home and services:**
  - `scry-integrations`: Home Assistant (entities of the chosen domains with their areas; toggle,
    turn on/off, brightness, scripts, scenes, automations, thermostat targets, covers, locks,
    vacuums – opening covers and unlocking are dangerous; status of chosen entities and pending
    updates), OPNsense (interfaces, gateways, services; restart or start a service; gateway and
    firmware status), UniFi Network through the local Integration API (devices and clients of a
    site; restart a device; device status), Synology DSM (shares and volumes; volume and drive
    health; a session that is renewed when DSM ends it, never in an address) and the seal state
    of HashiCorp Vault servers (`sys/health`, no token).
  - `scry-integrations`: authentik (applications with their launch address, outposts; outpost
    health: not connected, outdated), Uptime Kuma through public status pages (monitors; one
    check per monitor: down, pending, maintenance, up), Traefik (HTTP routers as a service
    catalogue with addresses from plain `Host` rules only; router errors, services with failing
    servers), Gitea/Forgejo and GitHub (repositories of owners or of the token; open Actions,
    issues, pull requests, copy clone URLs; failed workflow runs on the default branch). GitHub
    asks conditionally (`ETag`) and sends nothing while its rate limit is used up; its keyword
    is `ghub`, `gh` stays the web search.
  - `scry-integrations`: HTTP basic authentication in one place (`common::basic_auth`); read-only
    entries of all ten types checked through the engine (`tests/read_only.rs`).
  - `scry-net`: a 403 with a used-up quota is a rate limit; `RateLimited` says how long to wait,
    and such answers are not retried at once. `Http::read_body`/`decode` read an answer after its
    headers.
  - App: the ten types on the settings page "Integrations", with German and English labels and
    help texts; a new GitHub entry starts without an address.
  - Docs: a section per system in `docs/integrations.md` (rights of the account or token, how to
    create it) and the keys in `docs/configuration.md`.
- **Phase 4 – Infrastructure:**
  - `scry-status`: status hub that polls every source on its own schedule (with jitter), confirms
    a worse state twice before reporting it, reports recovery at once, keeps a short history and
    sends snapshots to the app; a refresh when the launcher opens (at most every 5 seconds).
  - `scry-integrations`: one module per system with a search provider and a status source,
    cached inventories (the search falls back on the last answer for up to ten times the cache
    time when a fetch fails), health checks without retries: web applications with HTTP checks
    (`services`), Proxmox VE, Proxmox Backup Server, Komodo, Docker through a read-only socket
    proxy (log links with `{name}`, `{id}`, `{short_id}`), Glances, Kubernetes (nodes,
    namespaces, workloads, pods with problems, ingresses; rollout restart, scale, delete pod) and
    Argo CD (applications; sync, refresh).
  - `scry-config`: `[[integrations.<type>]]` tables for every system, with `mode = "read-only"`.
  - App: status line in the launcher and the tray tooltip, all integration types on the settings
    page "Integrations".
  - Docs: `docs/integrations.md` (every system, the rights its account needs) and the keys in
    `docs/configuration.md`.
- **Phase 3 – Local sources:**
  - `scry-local`: applications (Start menu and Apps folder, with icons, run as administrator,
    file location), files through Everything's IPC (global from three characters, `f` with
    Everything syntax, previews, exclusions, start Everything when it is not running), Obsidian
    (vault detection, frontmatter, tags, headings, full text with excerpts, live index),
    calculator (functions, percentages, bases, units, German and English number formats), web
    search shortcuts with a fallback, system commands with confirmation (lock, sleep, hibernate,
    sign out, restart, shut down, empty recycle bin) plus settings pages and tools, window
    switcher, recently copied results (in memory only).
  - `scry-win`: Everything IPC client, shell icons as PNG, Start menu and Apps folder
    enumeration, top-level window list, power and session commands.
  - App: `scry-icon` protocol for icons (local paths and Apps folder entries only), local sources
    kept across reloads, settings page "Local sources" with an editor for lists of tables.
  - `scry-core`: transient providers (results not remembered); results of remote providers cannot
    reference local files for icons or previews.
  - `scry-config`: `[web]`, `[files]`, `[apps]`, `[obsidian]` with validation; emptied lists stay
    empty instead of falling back to defaults.
- **Phase 2 – Launcher shell:**
  - `scry-win`: shell actions on a COM thread with CRT-correct argument quoting, clipboard (with
    history exclusion for sensitive text), global hotkeys with conflict detection, robust
    foreground activation, fullscreen detection, monitor placement with DPI, autostart that
    respects the user's choice in Windows, system theme, accent and language.
  - `scry-app` (Tauri 2): resident launcher window with Mica/acrylic, rounded corners and
    content-sized height, tray icon, single instance with argument forwarding, live configuration
    reload, built-in commands (`>`) and keyword help (`?`), daily history maintenance.
  - User interface (Svelte 5): streaming results with stable selection and match highlighting,
    action panel, two-step confirmation, preview (sanitised Markdown), footer with failing
    sources, German and English; settings window with forms generated from the JSON schema,
    comment-preserving saves, credential management, Vault check, certificate pinning,
    diagnostics, audit log.
  - `scry-config`: comment-preserving edits of `scry.toml` (`edit`), value ranges in the schema.
  - `scry-core`: `ExecError` serialises as a flat object for the user interface.
- **Phase 1 – Foundation:**
  - Workspace with strict lints (no `unwrap`/`expect`, documented `unsafe`), CI and dependency
    checks.
  - `scry-config`: configuration model with JSON schema, tolerant loading (per section and entry)
    with line-accurate diagnostics, semantic validation with clamping, secret references that
    reject plaintext, live reload, service catalogue entries.
  - `scry-secrets`: Windows Credential Manager (UTF-16/UTF-8 compatible), HashiCorp Vault KV v2
    with token and AppRole sign-in, caching and seal detection, environment variables.
  - `scry-net`: HTTP client with Windows trust store, extra CA files, certificate pinning,
    certificate inspection, retries of idempotent requests only, classified errors.
  - `scry-core`: provider interface, keyword routing, fuzzy ranking with frecency, concurrent
    streaming search with deadlines, cancellation and remote debounce, fallback search, recent
    results, action risk levels with confirmation, read-only enforcement, audit log.

### Changed

- **New look: Latinum Glas:**
  - Launcher and settings follow the shared design of all Latinum apps: monochrome on a dark veil
    over the blurred desktop, white steps for surfaces, white as the only accent (primary button,
    switches, focus), muted status colours, line icons. Sizes are the shared compact ones:
    buttons and fields 26, corners 4/6/8, launcher rows 44, settings rows 40, menu entries 28.
  - The accent colour defaults to white (near-black in the light theme) instead of Windows'
    accent colour; a colour of one's own can still be set under Appearance.
  - New app symbol (crystal ball) for the installer, the tray and Scry's own entries.
- **Signed with the Latinum certificate:** `scry.exe`, `scryctl.exe` and the MSI of releases and
  test builds are signed with the self-issued Latinum code signing certificate shared by all
  Latinum apps, with a timestamp (secrets `LATINUM_SIGN_PFX_BASE64` and `LATINUM_SIGN_PASSWORD`;
  the former `SCRY_SIGN_*` secrets are no longer read). `packaging/sign.ps1` accepts only this
  certificate and checks the signature without `signtool verify /pa`, which fails for a
  certificate Windows does not trust; a release is published only signed. How to check the
  signature and optionally trust the certificate:
  [installation](docs/installation.md#signature).
- **Credentials: GitHub standard, credman names under the rule, reading and app list agree:**
  - GitHub's standard is now `apps/extern/github/latinum-releases-read#TOKEN` (entry
    `apps/extern/github/latinum-releases-read/TOKEN`), the Latinum token in Vault the updates
    read as well: GitHub tokens always live under `extern/github/<purpose>` with the field
    `TOKEN` in Homelab's Vault schema. The former `apps/windows/scry/app#GITHUB_TOKEN` does not
    exist in Vault, so Castellan never filled it. For the status of the runs the token needs
    Actions: Read.
  - A `credman:` name that follows the rule (`credman:apps/<path>/<FIELD>`) counts as
    `vault:apps/<path>#<FIELD>`: it is in the app list and Castellan fills it. Before, typing the
    shown entry name into a field took it out of `scry.json`. Any other `credman:` name under
    `apps/` (another case, or the shown default `apps/<path>#<FIELD>`) is refused with both forms
    that work, and an empty field with a standard now has the source "HashiCorp Vault", so the
    shown default typed in is that default. A name under the rule says that Castellan creates it
    instead of "only under scry/".
  - Empty credential fields show the Vault source as placeholder ("Default:
    apps/server/proxmox/api-scry#TOKEN_SECRET"), as in all Latinum apps; the entry name with `/`
    stays on the page *Credentials*.
- **Credentials from standard paths through the Windows Credential Manager:** `vault:` references
  are read from the entry named after them, which Castellan fills from Vault. A missing entry is
  named with its Vault source (German and English), also when reading Vault itself fails as well
  (Vault's reason follows).
- **Branches, test builds and releases:**
  - `scripts/release.ps1` takes the build number from `SCRY_BUILD_NUMBER` or
    `git rev-list --count HEAD` instead of its own counter `dist\build-number.txt`, and passes it
    to the builds of `scry.exe` and `scryctl.exe`.
  - The prerelease channel no longer promises test builds (settings text, configuration schema).
- **Automatic updates:** releases: the installer is now named `Scry-<version>-windows-x64.msi`
  (app version, without the build number); the workflow checks that it and `SHA256SUMS.txt` are
  there before publishing. The MSI's upgrade code is written down in `tauri.conf.json`.
- **Settings window polish:**
  - A form shows only fields that have an effect for its entry (Vault sign-in, TLS for
    `https://`, the access mode only for systems and sources with changing actions, settings that
    depend on another one); rarely needed fields are folded under "Advanced"; values that are set
    but have no effect are listed apart with "Remove".
  - Fields keep the order of the configuration model (the schema no longer sorts them).
  - Known sets are chosen from a list (log level, fallback search, Home Assistant domains) with
    "Other value…"; durations are a number and a unit; detected values (Everything, Claude Code,
    Codex, the Windows accent colour) are shown instead of asked for.
  - Integrations are added from one list; only systems with entries get a section.
  - The access mode follows the backend: each search source says whether its actions change
    something (`changes`); the window switcher and Scry's own commands have it too.
  - Durations show their range.
  - The health check's fields, the AI programs' settings and the default program only appear
    where they have an effect; Home Assistant domains show their defaults while the list is
    empty.
  - Vault can fetch and trust its certificate like the integrations.
  - A web application's `keyword` and an `icon` that is no `https://` address are reported as
    without effect (warnings); the icon help no longer promises names from icon sets.
  - Denser forms: 28 px controls, 4 px row padding, 12 px between groups, a 200 px label column.
- **Phase 7 – Status IPC and release:** the check whether a credential belongs to Scry (`scry/…`)
  moved to `scry-secrets`, shared by the settings window and `scryctl`.

### Deprecated

- **Credentials from standard paths through the Windows Credential Manager:** Scry reading Vault
  itself, which it does only while the entry of a `vault:` reference is missing and `[vault]` is
  configured; shown as a warning under Diagnostics.

### Fixed

- **Signing works when started from PowerShell 7:** `packaging/sign.ps1` loads Windows
  PowerShell's own `Microsoft.PowerShell.Security`. Started by the bundler from `release.ps1` in
  PowerShell 7 (the workflows' shell), it inherited PowerShell 7's module path, could not load
  `Get-AuthenticodeSignature` and failed every signed build since the Latinum certificate (test
  builds on `dev` since 02.12.).
- **Automatic updates:**
  - Code review of the updater: the release list's `ETag` only counts for the running version it
    was selected for (after a downgrade an update is offered again); an installer the API serves
    itself gets the download's deadline and progress; a failed "Check now" no longer lengthens
    the retries; the first status is read on a background thread, not during the start; German
    texts for two more errors.
  - A release is offered only with its tag exactly `v<version>`, and a prerelease never in the
    stable channel, also when `update.json` says otherwise (one test for the selection, the state
    file and the installation).
  - The confirmation dialog keeps the keyboard focus and gives it back when it closes.
- **The launcher stays on the screen:**
  - The window is no taller than its monitor's work area: growing past its bottom edge, it moves
    up (and back when it shrinks); when the work area is too small for *Visible results* rows,
    the list and the preview get fewer. The details of failing sources scroll in their own area.
  - German help of *Show recently used* names the command "Verlauf löschen".
  - The answer of an AI tool keeps to the room as well; shown on another monitor, the launcher
    fits that one at once.
- **The preview stays inside the window:** the preview next to the results is no taller than the
  list (`appearance.visible_results` rows) and scrolls inside: a long note no longer made the
  window grow out of the screen.
- **Recently used results follow today's settings:**
  - A source can bring a result of the recent list up to date before it is shown
    (`Provider::refresh`); Twitch gives a channel the actions its entry sets now. Started from
    the recent list, Enter opened the browser although Streamlink was chosen, as the copy was
    older.
  - Twitch: a channel started from the recent list and missing from the loaded list is looked up
    by asking Twitch again; an offline channel says "is not live right now" (asked once per half
    minute).
  - Launcher: with the action panel or a confirmation open, the mouse selects no other row; the
    panel closes when its result drops out of the list; the pointer is forgotten when the
    launcher hides and after new results.
- **Launcher: the selection stays at the top while results arrive:**
  - The selection followed the chosen result on every update, also while typing and while slower
    sources answered, and with it the list scrolled, often to its end. Now a new input starts at
    the top and the top stays selected; only a selection you moved (keys, mouse), the open action
    panel and a pending confirmation keep their result.
  - A row that comes under a resting pointer is no longer selected.
- **Settings window polish:**
  - Form controls are opaque and share one look in light and dark: dropdown lists were white with
    light grey text. A switch or a choice was marked like an error (red background) because every
    field was checked as a duration and an address.
  - Lists of numbers (status codes of a health check) are saved as numbers; they were saved as
    texts, and the backend skipped the whole entry.
  - A unit chosen for an empty field no longer invents a value.
  - The accent colour shows the Windows colour (`system_accent` in the UI state), not a colour of
    its own that is still saved.
- **General fixes:**
  - The app no longer ends right after its start: the synchronous `search` command started the
    search task outside the Tokio runtime, which panicked at the launcher's first search.
  - The settings window opens again: it was built inside an event handler of the main thread,
    which deadlocks on Windows (Scry stopped answering). It is built off the main thread now, one
    window at a time.
  - Credential fields: the chosen source stays, a name that does not fit a new source (such as
    `scry/proxmox` for an environment variable) is not carried over, and a wrong name is
    explained at the field. The Vault connection offers no Vault source for its own token. The
    sources are named "Windows Credential Manager", "Environment variable" and "HashiCorp
    Vault", each with a line on where the value comes from.
  - A refused save names the field and the reason in the status line; the list below names fields
    with the labels of the window instead of key paths. Invalid secret references have codes and
    German texts. Hints point to the settings page "Credentials".
- **After the follow-up reviews (phase 5 attempt 3, phase 6 attempt 3, phase 2 attempt 8):**
  - Proxmox VE, PBS, Komodo, Kubernetes and Argo CD no longer send a rejected token on every
    search, action and poll (`SignInGuard`, as the phase 5 systems).
  - Home Assistant reads the areas at once with a new token (the cache belongs to the token it
    was read with).
  - Codex: the safety net is an allow list (answer, reasoning, web search, plan, warning); any
    other item, a sub-agent included, ends the run with `tool-used`. Also switched off:
    `multi_agent`, `daemon_auto_start`, the plugin features, `code_mode_host`,
    `skill_mcp_dependency_install`. After `tool-used` the conversation forgets Codex's session:
    no resume, no terminal.
  - The search runs on the engine's own runtime when it is started outside one
    (`Engine::set_runtime`).
  - A connection takes at most 10 s to be established, also for an entry with a long `timeout`.
    An Everything query waits at most a minute.
  - Texts: no gap in the "store it" hint, the Windows name of the Credential Manager in German,
    "value" instead of "password" for every kind of credential, quotes by language, the local
    sources and sources by name in error paths, name lengths counted in bytes as in the backend.
- **Phase 7 – review round 1 (7.9):**
  - No client ends the IPC server any more: the next instance is created again after a failure,
    8 requests are answered at once, up to 32 connections wait at most 5 s, more are closed;
    `scryctl` tries again while the server has no room.
  - The pipe's label forbids reading up as well (`NWNR`): sandboxed processes cannot open it at
    all; the server checks each client's user and integrity.
  - Tessera: the clicks start `scry` / `scry --settings`, without a console window.
  - The log names a request's kind only, never a query; `scryctl status` removes control
    characters from the systems' texts; `scryctl secrets set` reads the first line of stdin,
    wipes its buffers, gives the echo back on Ctrl+C, says when a terminal cannot hide the input,
    and makes a running Scry forget values read from Vault (`secrets-changed`).
  - Release workflow: the tag must be on `main`, only the installer step sees the signing
    secrets, the checkout keeps no token, publishing is a job of its own with write access, the
    actions are on their current releases. `sign.ps1` leaves out an empty password.
- **Phase 7 – review round 2 (8.6):** a connection has 5 s from connecting for its turn and its
  request; a refused client gets an error instead of a silent close; a client with more rights
  than Scry (an elevated `scryctl`) is served again; the piped value is read into a buffer that
  does not grow.
- **Phase 6 – review (attempt 1):**
  - Answers and previews: Markdown filtered to an allow list of HTML text elements and
    attributes (no SVG/MathML, no images, nothing that loads; links as text), images shown as
    their alt text. The CSP allows no image from the network; web icons of services are fetched
    by the backend (`scry-icon` protocol, only configured addresses). A navigation guard keeps
    every window on Scry's own pages.
  - Codex's command and file tools are switched off by default (`shell_tool`, `unified_exec`,
    `view_image`; Codex 0.160.1 keeps `unified_exec` on, so a command, file change or MCP tool
    call without file access ends the run at once with `tool-used`); `ai.codex_read_files`
    allows reading in the read-only sandbox, with a warning on the settings page. Always off as
    well: `hooks`, `memories`, `shell_snapshot`; `--ignore-rules` in both command lines.
  - Claude Code: `--no-chrome`, `--safe-mode` (no hooks, plugins, skills, `CLAUDE.md`), `Read`,
    `Glob`, `Grep`, `WebFetch`, `REPL` and `Agent` denied as well.
  - A refused follow-up is taken back (its reason above the box, its text in it); `ai_follow_up`
    returns the turn, and a view that disagrees with the backend is rebuilt from it. No flash of
    the previous answer under a new follow-up; the spinner stops with the final event.
  - A conversation keeps its working folder for follow-ups and the terminal.
  - "Not signed in" and "usage limit" are recognised from structured fields first, from the text
    only with specific phrases and whole status codes.
  - The program starts suspended and runs only once it is in its job object; without a job it
    does not run. Output is read for one more second after the program exited.
- **Follow-ups: phase 5 attempt 2 (8.6), phase 4 attempt 4 (8.9), phase 3 attempt 6 (8.9):**
  - P5v2-M1: Home Assistant no longer takes the 401 of the area template for a rejected token.
    Every token without administrator rights gets it; such a token now only loses the area names
    (documented), search, actions and status keep working, and the template is not sent with
    that token again until the token or the configuration changes. Only a 401 on the states, an
    entity or a service call counts as a rejection.
  - P5v2-M2: OPNsense, UniFi, authentik, Traefik, Gitea and GitHub no longer send a rejected key
    on every search: `common::SignInGuard` (now with the kind of credential and the module's test
    of what rejects it, `SignInGuard::note`) waits a minute, then twice as long up to 30 minutes,
    for search, actions and polls alike; a changed secret or entry is tried at once. Rejected
    means 401, and the 403 authentik ("Token invalid/expired") and GitHub (failed-login limit)
    answer a bad token with; a rejection is no gap of one list or owner, and no further owner or
    repository is asked with it. Traefik without a password waits the same way.
  - P5v2-N1: the *stale* badge marks only the lists that show an old answer (OPNsense gateways,
    interfaces and services, UniFi devices and clients each on their own); the guard's message
    names the credential ("as soon as the token changes"); requests under way together count as
    one attempt and double the wait once; one rule for how long an old answer is kept,
    `common::stale_limit` (ten times the cache time, at most 15 minutes), also for workflow
    verdicts, the OPNsense firmware check and the health of authentik's outposts (documented in
    `docs/integrations.md`, "Status overview").
  - P4v4-N1: unit tests in `kubernetes.rs`, `komodo.rs` and `pbs.rs` for the time limit of
    carried parts and their *stale* badge, and for the owners resolved after the carry-over; the
    parts are named by constants (Kubernetes resources, Komodo's requests, the lists of OPNsense,
    authentik and Traefik).
  - P4v3-N2: tests against local servers connect patiently (30 s) instead of within 4 s
    (`scry-net` unit tests, `tls_e2e`, the phase 1 reviewer tests, the integrations' unit tests);
    an integration entry with its own `timeout` may also take that long to connect (otherwise
    4 s), so the reviewer tests with `timeout = "60s"` are patient as well.
  - P4v3-N3 rest: "Check connection" in the settings no longer shows a result that arrives after
    a save; it asked the configuration from before (component test).
  - P3v6-N1: an Everything query has one deadline: sending it and waiting for the answer share
    the time limit (no fresh wait after a slow send), and the caller waits only a moment longer
    for the hand-over. The limit is the engine's search time limit (`search.timeout`, 1.5 s by
    default, `EverythingIndex::set_timeout`) instead of a fixed 2 s, so Everything is not kept
    busy with an answer nobody sees. Test `crates/win/tests/everything_deadline.rs`; the
    late-answer test in `app/tests/review_phase3_v1.rs` uses a stand-in under an instance of its
    own and runs even while the real Everything runs.
  - Everything (`fd6d123`, before this round): queries are sent without `SMTO_ABORTIFHUNG`, so an
    Everything that is busy indexing (Windows takes it for hung) still answers within the time
    limit instead of failing at once; a really hung one costs that limit per query, without a
    queue building up. The two tests against the real Everything run only on request
    (`cargo test -p scry-win live_query -- --ignored`, `cargo test -p scry-local live_search --
    --ignored`; see the README).
  - Reviewer tests adopted: `crates/integrations/tests/review_phase5_v2.rs`,
    `review_phase4_v4.rs` and `crates/win/tests/review_phase3_v6.rs`; `review_phase5_v1.rs`
    adapted to the narrower *stale* badge.
- **Phase 5 – review round 1 (8.2):**
  - P5-H1: a password DSM rejects is no longer sent on every search and poll
    (`common::SignInGuard`): the remembered error is returned at once for a minute, then twice as
    long after each further rejection (up to 30 minutes), or until the password changes; a failed
    sign-in no longer asks the storage with the same password. The same for a token Home
    Assistant rejects (401). "Check connection" tries once.
  - P5-M1: Home Assistant, OPNsense, UniFi, Synology and Vault ask once per poll, without retries
    (`common::clients`, `Cache::get_fresh`); the search keeps the last answer after a failed
    poll, marked *stale*.
  - P5-M2: a part that fails once keeps its last answer (for up to ten times the cache time,
    `common::AnsweredParts`) and is a check of its own: OPNsense interfaces, services, gateways
    and the firmware check, UniFi clients, Synology shares and storage, authentik applications
    and outposts (and an outpost's health), Uptime Kuma pages, Traefik routers and services,
    Gitea and GitHub owners (and a repository's runs). Results from such a part are *stale* in
    the search. Tests through the hub: `tests/partial_failures.rs`.
  - P5-N1: Home Assistant binary sensors map by device class (closed doors and quiet motion
    sensors are fine; open openings and unlocked locks degraded; `off` is down only for
    connectivity, power, plug, running and presence).
  - P5-N2: a Traefik rule with any negation gives no address.
  - P5-N3: GitHub's secondary rate limit as a plain 403 pauses like a used-up limit.
  - P5-N4: no "repairs" promise in the configuration docs and schema, UniFi wording, one
    "Homelab integrations" section in `SECURITY.md` with the true origin of the check links.
  - P5-N5: OPNsense polls only gateways and firmware, UniFi only the devices; GitHub keeps at
    most 128 answers and 4 MiB for conditional requests; failed Home Assistant area fetches are
    not repeated for five minutes.
  - P5-N6: Traefik routers with the host of a `services` bookmark are not listed again; routers
    get no HTTP/TLS check of their own (documented).
  - Risky API assumptions made safer: the DSM sign-in falls back to `webapi/auth.cgi` (DSM 6);
    OPNsense services are read with `rowCount=-1`.
  - Reviewer tests adopted: `crates/integrations/tests/review_phase5_v1.rs`.
- **Phase 4 – follow-up review (8.7):**
  - P4v3-M1: a list taken over from an earlier answer keeps the time of its last real answer
    (`common::AnsweredParts`), so carrying it again does not make it younger; after ten times the
    cache time only its gap is reported. Results from such a list carry the badge *stale*
    (Kubernetes, Komodo, PBS). PBS does not judge the groups of a datastore in a chosen state
    (unmounted, maintenance, no right): an old list does not turn into overdue backups.
  - P4v3-N1: PBS recognises a chosen state by the kind of error (HTTP 403) and PBS's own message
    ("is not mounted", maintenance), no longer by words anywhere in the error text (a port with
    "403", "Permission denied" of an unreadable chunk store are outages again).
  - P4v3-N3: Kubernetes resolves the deployment of a pod after the carry-over, so new pods of a
    namespace whose deployment list failed once still show their deployment.
  - Reviewer tests adopted: `crates/integrations/tests/review_phase4_v3.rs`.
- **Phase 4 – review round 2 (8.6):**
  - A list that fails once (Kubernetes pods of a namespace, a Komodo list, the backup groups of a
    PBS datastore) keeps what it held last time, so its confirmed problems do not vanish and come
    back two polls later; the part is still reported as not readable.
  - `!` alone lists unknown checks too; errors and "no answer yet" follow the search text; the
    status line says "unknown" for both.
  - "Check connection" forgets its results when the entry is saved again.
  - A datastore that is not mounted on purpose, in maintenance mode or not readable for the
    account is "unknown", not "down".
  - Komodo: an action offered for a state that has changed since (a stopped stack that runs by
    now) is refused until searched and confirmed again.
  - The hub skips "refresh now" while a poll runs; `! *` is in the docs; unit and integration
    tests allow generous timeouts against the local mock servers.
- **Phase 4 – review round 1 (8.0):**
  - Status hub: opening the launcher while the configuration reloads can no longer deadlock; a
    check that appears with a problem (a restarting container, a pod) is confirmed over two polls
    like any other change to worse, also when the bad state changes on the way; a system that has
    not answered yet is "unknown", not "ok"; "Show all" (`! *`) lists every check; links of
    checks open only web addresses; the status line reaches the launcher and the tray only when
    it changes.
  - PBS reads the backup groups per datastore: an unreadable datastore (not mounted, maintenance,
    no rights) is reported with its reason, the others stay searchable and checked. Kubernetes
    and Komodo keep the lists that answered; a forbidden namespace or a failing list is an
    "unknown" check of its own.
  - Integrations that cannot be set up (for example an invalid CA file) appear as diagnostics in
    the launcher and the settings, on the card of their entry; every card has "Check
    connection", which asks the saved entry once and words the result or the error.
  - Status polls fetch anew without retries but no longer throw away the search's fallback; the
    search keeps the last inventory after a failed poll and marks such results as stale.
  - Proxmox: the bare token secret is redacted as well; node CPU and memory load (degraded from
    90 %) and guests HA should run are checked.
  - Komodo: deploying a running stack or deployment is dangerous (it recreates the containers);
    `unhealthy` is degraded in Docker and Komodo alike.
  - Less load: Argo CD asks only for the fields it reads, Kubernetes no longer lists finished
    pods.
  - Shared helpers in `common`, no dead code; docs: status confirmation, `expect_status`, the
    defaults of `services`, Komodo rights for actions, `!` and the integration keywords in the
    launcher guide, a phase 4 section in `SECURITY.md`.
  - Reviewer tests adopted (`crates/integrations/tests/review_phase4_v1.rs`,
    `ui/src/review/phase-4-attempt-1.test.ts`).
- **Phase 3 follow-up (8.9) and phase 2 follow-up (8.7):**
  - The "Default" button of the fallback search also works when the file switches it off
    (`fallback = ""`); an empty text is a value of its own when the window compares edits.
  - A text among web search engines in an inline list keeps the positions of the others;
    warnings about vault paths and keyword collisions name the place in the file.
  - The same vault folder configured twice (or also detected) is indexed once; `o` says when
    vaults are still being looked at; folders with a dot in their name count for the Start menu
    watcher.
- **Phase 3 – review round 2 (8.7) and phase 2 follow-up (8.9):**
  - Settings: after a web search engine or a vault the loader skipped, edits land on the shown
    entry in the file (positions are translated for every list of tables, not only
    integrations); replacing such a list as a whole is refused while it hides an entry.
  - Obsidian: every vault folder is checked on its own thread and indexed as soon as it answers;
    retries of unreachable vaults no longer hold up following changes.
  - Calculator: `0.125` is a decimal in German as well (no thousands after a leading zero).
  - Tolerant loading can repair any number of mistakes; it never falls back silently.
  - Applications: only shortcuts, programs and folders in watched folders trigger a new reading,
    at the latest 10 s after the first change.
  - Everything: reply ids are not guessable; `files.instance` names an Everything instance, and
    Everything 1.5's "1.5a" is found as well; dropped answers are logged; `SECURITY.md` says what
    is checked.
  - The local sources status and the folder dialog run off the async workers, status requests do
    not overlap; the icon thread can be replaced again after ten minutes; `Note` fields are read
    through getters.
  - The fallback web search has a "Default" button next to it, and its help names the default;
    inline lists check the form of their entries both ways.
- **Phase 3 – review round 1 (7.5):**
  - Icon requests with multi-byte characters no longer end the process; mapped network drives
    are refused like UNC paths. The icon thread has a bounded queue, a message loop, remembers
    failures for a minute and is replaced when a call hangs; folders keep their own icon.
  - Built-in web search engines can be edited, reordered and removed in the settings window even
    when `scry.toml` has no `[web]` yet.
  - Everything: every query has its own reply id; late or foreign answers are dropped.
  - Obsidian: vaults are found, checked and watched in the background, so a share that is
    offline does not hold up start or reload; unreachable vaults are tried again every minute and
    named in the search. Lower-case search text is prepared once; the search runs off the async
    workers and stops when the user typed on. Excerpts work for characters that grow when
    lower-cased; a plain `aliases: My Project` is one alias; deleted attachments and folders no
    longer re-read the whole vault; a hint while the vaults are indexed.
  - A mistake in `[web]`, `[files]`, `[apps]` or `[obsidian]` costs only the key or entry it is
    in; exclusions and the other engines stay.
  - Recently copied (`cb`) filters by the typed text; the calculator copies `2*(3+4) = 14`, takes
    `sqrt 2` without parentheses, German input with a dot and thousands separators, and shows
    conversions with four decimals.
  - Applications: the folder limit ends the walk of that folder; only uninstallers of other
    programs are hidden; the Start menu is watched; `>reload` reads vaults and programs again.
  - Files: no text previews from mapped network drives; in the global search Everything's own
    order only with a search function (`ext:`, `path:`).
  - Settings, "Local sources": status of each source, "Browse …" for folders and Everything.exe,
    moving list entries up and down, commas allowed in path lists.
  - Docs: launcher, configuration, architecture and a "Local sources" section in `SECURITY.md`.
- **Phase 2 – follow-up review (8.8):** clearing the fallback web search switches it off
  (`fallback = ""`) instead of bringing back `"g"`; a held `Tab` or `Escape` no longer closes the
  action panel right away; a save without effect shows the file again and counts as answered when
  closing or quitting.
- **Phase 2 – review round 1 (7.6):**
  - Autostart has one switch (`general.autostart`) and follows it on every applied configuration;
    "About" only shows the state, a note explains an autostart Windows switched off.
  - The language is reactive state: both windows render in the backend's language from the start
    and follow changes; backend messages (reload, history, hotkey problems, save failures,
    Windows errors by code) and every settings help text exist in German and English; the tray
    menu is relabelled.
  - Every backend command has its own permission; the launcher gets only search, run and window
    commands. Credential commands work only on `scry/…` entries (checked in the backend);
    certificates can only be inspected for `https://` addresses.
  - Confirmations ignore a held or bouncing Enter and wait until no action runs;
    `Ctrl/Shift+Enter` without a second/third action does nothing.
  - Reopening the launcher within a minute searches again (no stale "loading").
  - Theme, accent and display language follow Windows live (appearance watcher).
  - Settings: unsaved changes are kept when closing (save / discard / cancel), a file changed
    elsewhere is detected by revision and never overwritten, warnings after saving are listed,
    actions report success and failure.
  - One reload path with revisions (watcher, save, command); a changed hotkey that cannot be
    registered keeps the previous one; Scry's own commands are not audited.
  - `scry.toml` edits: inline entries are editable, CRLF files keep CRLF, a new error is refused
    even when another one is fixed.
  - Accessibility: announced result count, visible focus, required fields, failure reasons as
    text (`Ctrl+I`, which also shows the preview in narrow windows).
  - Windows: no menu activation by the foreground workaround (mask key), maximised windows are
    not "fullscreen", opaque background without Mica/acrylic support, settings centred on the
    launcher's monitor, start errors in a message box, file I/O commands off the main thread.
  - Tests: app layer (autostart, the reload decision `should_apply`, built-ins, launcher rules,
    tray, commands; the reload path itself needs a running app and is not covered), every
    settings page, action panel, language switch, close guard, conflicts; reviewer tests adopted.
- **Phase 2 – review round 2 follow-up:**
  - Settings: clearing a field of an inline entry (`services = [{ … }]`) removes the key;
    removing works inside inline tables and lists like setting does. A path that does not fit the
    file is an error instead of being skipped, an entry is never replaced by a plain value, and a
    save whose changes leave the file as it is reports "unchanged" instead of "Saved" (P2v2-M1).
    Edits of integration entries land on the right entry even when the loader skipped a broken
    one before it; replacing or removing a list with such hidden entries is refused, and errors
    that only move to another index no longer count as new.
  - Launcher: holding a key repeats only moving the selection; `Alt+1…9`, action shortcuts,
    `Tab`, `Shift+Delete` and the other commands act once per press (P2v2-N1).
  - The settings window shows configuration, diagnostics and revision of one version of the file,
    so the conflict check also covers a file that is newer than the running configuration
    (P2v2-N2).
  - Autostart: a failed write of the `Run` entry is shown in the settings; switched off in the
    configuration, an entry Windows disabled is removed; the Task Manager note appears only while
    "Start with Windows" is on (P2v2-N3).
  - "Quit" with unsaved settings brings the settings window to the front and asks (save,
    discard, cancel) before Scry ends (P2v2-N4).
  - German texts for the diagnostics of `scry.toml` (codes with values and effects, English as
    the fallback), the errors of the settings commands (`CommandError` with codes for
    credentials, Vault, certificates, files), the reasons of failed sources, and the settings
    window title, which now follows a language change (P2v2-N5).
  - A configuration file that cannot be read is reported as such ("cannot read …"), not as a
    write failure (P2v2-N6).
  - The launcher's API no longer offers `providers`, which its window may not call (P2v2-N7).
  - Double-encoded characters fixed; a test keeps the repository's text files free of them
    (P2v2-N8).
  - Reload from the tray runs off the main thread; a backdrop Windows refuses no longer disables
    the others, and a working one clears the memory; removing a list item removes only that one;
    clearer note on which credential names Scry can store (P2v2-N9).
  - Reviewer tests of round 2 adopted (`app/tests/review_phase2_v2.rs`,
    `ui/src/review/phase-2-attempt-2.test.ts`).
- **Phase 1 – review round 2 (findings of phase-1-attempt-1):**
  - Concurrent searches: generation and cancellation token are assigned atomically (P1-M3).
  - Network errors no longer contain request URLs; registered connection secrets are removed from
    every error, credential headers are marked sensitive, bodies are size-limited (P1-M2,
    P1-N10).
  - Remote providers may only open http(s) addresses; programs and local files are refused and
    dropped from their results (P1-M5).
  - Invalid integration values are really reset when the diagnostic says so; names are trimmed
    (P1-M1, P1-N11).
  - Panicking providers are reported as failed; no provider stays pending in the final update
    (P1-M4).
  - Confirmation is a one-time token bound to item and action; the audit log records actions
    before they run and refuses to run without it; results on screen are checked against
    reconfigured providers; `[providers.<id>] mode` can force read-only (P1-N4, P1-N5, P1-N6).
  - Frecency half-life and audit retention follow the configuration; `Engine::maintain` prunes
    (P1-N7).
  - Secret buffers are wiped; nested AppRole mounts; warning for plain-http Vault (P1-N8, P1-N9).
  - Diagnostics never quote rejected secret values; suggestions for unknown keys inside sections;
    `log_level` is validated; case-insensitive matching (P1-N1, P1-N3, P1-N11, P1-M6).
  - Architecture documentation matches the code (P1-M6); reviewer tests adopted (P1-N12).
