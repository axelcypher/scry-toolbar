# Changelog

## Unreleased

### Phase 6 – AI

- `scry-ai`: Claude Code and Codex through their official command line programs with the user's
  own login. Finds `claude.exe`/`codex.exe` (configured path, `PATH`, the native `codex.exe`
  behind an npm shim; scripts are never started), runs a question without a shell (stdin closed,
  empty working folder, time limit, bounded output, the whole process tree ended on cancel),
  parses the JSON lines of both programs defensively, keeps conversations in memory only and
  continues them through the programs' sessions (`--resume`, `exec resume`). Tool policy:
  Claude Code with web search only and no MCP servers, Codex in its read-only sandbox without
  the user's `config.toml`.
- Launcher: keywords `cc`, `cx` and `ai`; Enter opens the answer view (streamed, sanitised
  Markdown, follow-ups, copy answer or conversation, open in terminal, new question; Esc cancels,
  a second Esc goes back). Answers keep running while the launcher is hidden.
- App: commands `ai_ask`, `ai_follow_up`, `ai_cancel`, `ai_conversation`, `ai_copy`,
  `ai_open_terminal` for the launcher, `ai_check` for the settings window only.
- `scry-win`: job objects with kill-on-close (`ProcessTree`).
- `scry-config`: `[ai]`, `[ai.claude]`, `[ai.codex]` with validation.
- Settings: page "AI" with what was found (path, version) and the settings.
- Docs: `docs/ai.md`, `[ai]` in `docs/configuration.md`, "AI tools" in `SECURITY.md`.
- After the review (attempt 1):
  - Answers and previews: Markdown filtered to an allow list of HTML text elements and
    attributes (no SVG/MathML, no images, nothing that loads; links as text), images shown as
    their alt text. The CSP allows no image from the network; web icons of services are fetched
    by the backend (`scry-icon` protocol, only configured addresses). A navigation guard keeps
    every window on Scry's own pages.
  - Codex has no shell and no file access by default (`shell_tool`, `unified_exec`,
    `view_image` off); `ai.codex_read_files` allows reading in the read-only sandbox, with a
    warning on the settings page. Always off as well: `hooks`, `memories`, `shell_snapshot`;
    `--ignore-rules` in both command lines.
  - Claude Code: `--no-chrome`, `--safe-mode` (no hooks, plugins, skills, `CLAUDE.md`),
    `Read`, `Glob`, `Grep`, `WebFetch`, `REPL` and `Agent` denied as well.
  - A refused follow-up is taken back (its reason above the box, its text in it); `ai_follow_up`
    returns the turn, and a view that disagrees with the backend is rebuilt from it. No flash of
    the previous answer under a new follow-up; the spinner stops with the final event.
  - A conversation keeps its working folder for follow-ups and the terminal.
  - "Not signed in" and "usage limit" are recognised from structured fields first, from the
    text only with specific phrases and whole status codes.
  - The program starts suspended and runs only once it is in its job object; without a job it
    does not run. Output is read for one more second after the program exited.

### Phase 4 – Infrastructure

- `scry-status`: status hub that polls every source on its own schedule (with jitter), confirms
  a worse state twice before reporting it, reports recovery at once, keeps a short history and
  sends snapshots to the app; a refresh when the launcher opens (at most every 5 seconds).
- `scry-integrations`: one module per system with a search provider and a status source, cached
  inventories (the search falls back on the last answer for up to ten times the cache time when
  a fetch fails), health checks without retries:
  web applications with HTTP checks (`services`), Proxmox VE, Proxmox Backup Server, Komodo,
  Docker through a read-only socket proxy (log links with `{name}`, `{id}`, `{short_id}`),
  Glances, Kubernetes (nodes, namespaces, workloads, pods with problems, ingresses; rollout
  restart, scale, delete pod) and Argo CD (applications; sync, refresh).
- `scry-config`: `[[integrations.<type>]]` tables for every system, with `mode = "read-only"`.
- App: status line in the launcher and the tray tooltip, all integration types on the settings
  page "Integrations".
- Docs: `docs/integrations.md` (every system, the rights its account needs) and the keys in
  `docs/configuration.md`.

### Phase 3 – Local sources

- `scry-local`: applications (Start menu and Apps folder, with icons, run as administrator,
  file location), files through Everything's IPC (global from three characters, `f` with
  Everything syntax, previews, exclusions, start Everything when it is not running), Obsidian
  (vault detection, frontmatter, tags, headings, full text with excerpts, live index),
  calculator (functions, percentages, bases, units, German and English number formats), web
  search shortcuts with a fallback, system commands with confirmation (lock, sleep, hibernate,
  sign out, restart, shut down, empty recycle bin) plus settings pages and tools, window switcher,
  recently copied results (in memory only).
- `scry-win`: Everything IPC client, shell icons as PNG, Start menu and Apps folder enumeration,
  top-level window list, power and session commands.
- App: `scry-icon` protocol for icons (local paths and Apps folder entries only), local sources
  kept across reloads, settings page "Local sources" with an editor for lists of tables.
- `scry-core`: transient providers (results not remembered); results of remote providers cannot
  reference local files for icons or previews.
- `scry-config`: `[web]`, `[files]`, `[apps]`, `[obsidian]` with validation; emptied lists stay
  empty instead of falling back to defaults.

### Phase 4 – review round 2 (8.6) fixed

- A list that fails once (Kubernetes pods of a namespace, a Komodo list, the backup groups of a
  PBS datastore) keeps what it held last time, so its confirmed problems do not vanish and come
  back two polls later; the part is still reported as not readable.
- `!` alone lists unknown checks too; errors and "no answer yet" follow the search text; the
  status line says "unknown" for both.
- "Check connection" forgets its results when the entry is saved again.
- A datastore that is not mounted on purpose, in maintenance mode or not readable for the
  account is "unknown", not "down".
- Komodo: an action offered for a state that has changed since (a stopped stack that runs by now)
  is refused until searched and confirmed again.
- The hub skips "refresh now" while a poll runs; `! *` is in the docs; unit and integration tests
  allow generous timeouts against the local mock servers.

### Phase 4 – review round 1 (8.0) fixed

- Status hub: opening the launcher while the configuration reloads can no longer deadlock; a
  check that appears with a problem (a restarting container, a pod) is confirmed over two polls
  like any other change to worse, also when the bad state changes on the way; a system that has
  not answered yet is "unknown", not "ok"; "Show all" (`! *`) lists every check; links of checks
  open only web addresses; the status line reaches the launcher and the tray only when it
  changes.
- PBS reads the backup groups per datastore: an unreadable datastore (not mounted, maintenance,
  no rights) is reported with its reason, the others stay searchable and checked. Kubernetes and
  Komodo keep the lists that answered; a forbidden namespace or a failing list is an "unknown"
  check of its own.
- Integrations that cannot be set up (for example an invalid CA file) appear as diagnostics in
  the launcher and the settings, on the card of their entry; every card has "Check connection",
  which asks the saved entry once and words the result or the error.
- Status polls fetch anew without retries but no longer throw away the search's fallback; the
  search keeps the last inventory after a failed poll and marks such results as stale.
- Proxmox: the bare token secret is redacted as well; node CPU and memory load (degraded from
  90 %) and guests HA should run are checked.
- Komodo: deploying a running stack or deployment is dangerous (it recreates the containers);
  `unhealthy` is degraded in Docker and Komodo alike.
- Less load: Argo CD asks only for the fields it reads, Kubernetes no longer lists finished pods.
- Shared helpers in `common`, no dead code; docs: status confirmation, `expect_status`, the
  defaults of `services`, Komodo rights for actions, `!` and the integration keywords in the
  launcher guide, a phase 4 section in `SECURITY.md`.
- Reviewer tests adopted (`crates/integrations/tests/review_phase4_v1.rs`,
  `ui/src/review/phase-4-attempt-1.test.ts`).

### Phase 3 follow-up (8.9) and phase 2 follow-up (8.7) fixed

- The "Default" button of the fallback search also works when the file switches it off
  (`fallback = ""`); an empty text is a value of its own when the window compares edits.
- A text among web search engines in an inline list keeps the positions of the others; warnings
  about vault paths and keyword collisions name the place in the file.
- The same vault folder configured twice (or also detected) is indexed once; `o` says when vaults
  are still being looked at; folders with a dot in their name count for the Start menu watcher.

### Phase 3 – review round 2 (8.7) and phase 2 follow-up (8.9) fixed

- Settings: after a web search engine or a vault the loader skipped, edits land on the shown
  entry in the file (positions are translated for every list of tables, not only integrations);
  replacing such a list as a whole is refused while it hides an entry.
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

### Phase 3 – review round 1 (7.5) fixed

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

### Phase 2 – follow-up review (8.8) fixed

- Clearing the fallback web search switches it off (`fallback = ""`) instead of bringing back
  `"g"`; a held `Tab` or `Escape` no longer closes the action panel right away; a save without
  effect shows the file again and counts as answered when closing or quitting.

### Phase 2 – Launcher shell

- `scry-win`: shell actions on a COM thread with CRT-correct argument quoting, clipboard (with
  history exclusion for sensitive text), global hotkeys with conflict detection, robust foreground
  activation, fullscreen detection, monitor placement with DPI, autostart that respects the user's
  choice in Windows, system theme, accent and language.
- `scry-app` (Tauri 2): resident launcher window with Mica/acrylic, rounded corners and content-
  sized height, tray icon, single instance with argument forwarding, live configuration reload,
  built-in commands (`>`) and keyword help (`?`), daily history maintenance.
- User interface (Svelte 5): streaming results with stable selection and match highlighting,
  action panel, two-step confirmation, preview (sanitised Markdown), footer with failing sources,
  German and English; settings window with forms generated from the JSON schema, comment-
  preserving saves, credential management, Vault check, certificate pinning, diagnostics, audit log.
- `scry-config`: comment-preserving edits of `scry.toml` (`edit`), value ranges in the schema.
- `scry-core`: `ExecError` serialises as a flat object for the user interface.

### Phase 2 – review round 1 (7.6) fixed

- Autostart has one switch (`general.autostart`) and follows it on every applied configuration;
  "About" only shows the state, a note explains an autostart Windows switched off.
- The language is reactive state: both windows render in the backend's language from the start
  and follow changes; backend messages (reload, history, hotkey problems, save failures,
  Windows errors by code) and every settings help text exist in German and English; the tray
  menu is relabelled.
- Every backend command has its own permission; the launcher gets only search, run and window
  commands. Credential commands work only on `scry/…` entries (checked in the backend);
  certificates can only be inspected for `https://` addresses.
- Confirmations ignore a held or bouncing Enter and wait until no action runs; `Ctrl/Shift+Enter`
  without a second/third action does nothing.
- Reopening the launcher within a minute searches again (no stale "loading").
- Theme, accent and display language follow Windows live (appearance watcher).
- Settings: unsaved changes are kept when closing (save / discard / cancel), a file changed
  elsewhere is detected by revision and never overwritten, warnings after saving are listed,
  actions report success and failure.
- One reload path with revisions (watcher, save, command); a changed hotkey that cannot be
  registered keeps the previous one; Scry's own commands are not audited.
- `scry.toml` edits: inline entries are editable, CRLF files keep CRLF, a new error is refused
  even when another one is fixed.
- Accessibility: announced result count, visible focus, required fields, failure reasons as text
  (`Ctrl+I`, which also shows the preview in narrow windows).
- Windows: no menu activation by the foreground workaround (mask key), maximised windows are not
  "fullscreen", opaque background without Mica/acrylic support, settings centred on the
  launcher's monitor, start errors in a message box, file I/O commands off the main thread.
- Tests: app layer (autostart, the reload decision `should_apply`, built-ins, launcher rules,
  tray, commands; the reload path itself needs a running app and is not covered), every settings
  page, action panel, language switch, close guard, conflicts; reviewer tests adopted.

### Phase 2 – review round 2 follow-up

- Settings: clearing a field of an inline entry (`services = [{ … }]`) removes the key; removing
  works inside inline tables and lists like setting does. A path that does not fit the file is an
  error instead of being skipped, an entry is never replaced by a plain value, and a save whose
  changes leave the file as it is reports "unchanged" instead of "Saved" (P2v2-M1). Edits of
  integration entries land on the right entry even when the loader skipped a broken one before
  it; replacing or removing a list with such hidden entries is refused, and errors that only move
  to another index no longer count as new.
- Launcher: holding a key repeats only moving the selection; `Alt+1…9`, action shortcuts, `Tab`,
  `Shift+Delete` and the other commands act once per press (P2v2-N1).
- The settings window shows configuration, diagnostics and revision of one version of the file,
  so the conflict check also covers a file that is newer than the running configuration (P2v2-N2).
- Autostart: a failed write of the `Run` entry is shown in the settings; switched off in the
  configuration, an entry Windows disabled is removed; the Task Manager note appears only while
  "Start with Windows" is on (P2v2-N3).
- "Quit" with unsaved settings brings the settings window to the front and asks (save, discard,
  cancel) before Scry ends (P2v2-N4).
- German texts for the diagnostics of `scry.toml` (codes with values and effects, English as the
  fallback), the errors of the settings commands (`CommandError` with codes for credentials,
  Vault, certificates, files), the reasons of failed sources, and the settings window title,
  which now follows a language change (P2v2-N5).
- A configuration file that cannot be read is reported as such ("cannot read …"), not as a write
  failure (P2v2-N6).
- The launcher's API no longer offers `providers`, which its window may not call (P2v2-N7).
- Double-encoded characters fixed; a test keeps the repository's text files free of them
  (P2v2-N8).
- Reload from the tray runs off the main thread; a backdrop Windows refuses no longer disables
  the others, and a working one clears the memory; removing a list item removes only that one;
  clearer note on which credential names Scry can store (P2v2-N9).
- Reviewer tests of round 2 adopted (`app/tests/review_phase2_v2.rs`,
  `ui/src/review/phase-2-attempt-2.test.ts`).

### Phase 1 – Foundation

- Workspace with strict lints (no `unwrap`/`expect`, documented `unsafe`), CI and dependency checks.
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

#### Review round 2 (findings of phase-1-attempt-1)

- Concurrent searches: generation and cancellation token are assigned atomically (P1-M3).
- Network errors no longer contain request URLs; registered connection secrets are removed from
  every error, credential headers are marked sensitive, bodies are size-limited (P1-M2, P1-N10).
- Remote providers may only open http(s) addresses; programs and local files are refused and
  dropped from their results (P1-M5).
- Invalid integration values are really reset when the diagnostic says so; names are trimmed
  (P1-M1, P1-N11).
- Panicking providers are reported as failed; no provider stays pending in the final update (P1-M4).
- Confirmation is a one-time token bound to item and action; the audit log records actions before
  they run and refuses to run without it; results on screen are checked against reconfigured
  providers; `[providers.<id>] mode` can force read-only (P1-N4, P1-N5, P1-N6).
- Frecency half-life and audit retention follow the configuration; `Engine::maintain` prunes (P1-N7).
- Secret buffers are wiped; nested AppRole mounts; warning for plain-http Vault (P1-N8, P1-N9).
- Diagnostics never quote rejected secret values; suggestions for unknown keys inside sections;
  `log_level` is validated; case-insensitive matching (P1-N1, P1-N3, P1-N11, P1-M6).
- Architecture documentation matches the code (P1-M6); reviewer tests adopted (P1-N12).
