# Security

Scry holds credentials for homelab systems that can start, stop and reconfigure machines.
Its design rules:

- **No secrets in files Scry writes.** The configuration contains only references
  (`credman:`, `vault:`, `env:`); a value that looks like a pasted credential is rejected.
- **Secrets in memory are wiped** when dropped (`SecretString`, zeroised) and have no `Display`;
  intermediate buffers of the Credential Manager are wiped as well. Buffers inside the HTTP stack
  (request bodies, responses) are not under Scry's control and are not wiped.
- **Errors carry no secrets.** Network errors are built without the request URL (only the
  host); every HTTP client registers the credentials of its connection and removes them from all
  of its errors, including error bodies that echo a token; credential headers are marked
  sensitive. Configuration diagnostics never quote a rejected secret value. Log lines use
  redacted URLs.
- **TLS is verified** against the Windows certificate store, an additional CA file, or a pinned
  SHA-256 fingerprint. Skipping verification is possible but reported as a warning.
- **Actions are described by providers and executed by the engine**: the user interface only
  sends an item id and an action id, resolved against the engine's own result list, so a
  compromised web view cannot start arbitrary programs. Results of remote systems may only open
  web addresses. One provider starts a program itself: Twitch's "Open in Streamlink" runs
  `streamlink.exe` (configured or found on this PC, a full path to an `.exe`, never a script)
  without a console window, with two arguments only, `https://www.twitch.tv/<channel>` and
  `best`, for a channel of the current list whose name consists of `a-z`, `0-9` and `_`.
  The same holds for Chatterino (`chat = "chatterino"`): the configured or found
  `chatterino.exe`, with `--activate t:<channel>` only; and for Cavea ("Open in Cavea", or
  any way to open set to Cavea): the configured or found `Cavea.exe`, with `--kanal <channel>`
  only. For a combined Enter the provider asks
  the app to open the channel's https page and its chat page, and to copy the channel name.
  The sources `powershell` and `cmd` run what the user typed after their keyword, in a new tab
  of Warp (through a tab config file Scry writes into Warp's own folder and removes half a
  minute later); they are local, answer only with their keyword, run only the command of the
  result chosen (its id is made from the command), are hidden in read-only mode and recorded
  in the audit log. The audit log keeps the command as typed for its retention: a secret typed
  into a command is stored there in plain text. Read-only modes are enforced in the engine (also when forced by the
  configuration). Actions that need confirmation run only with a one-time token bound to that
  item and action. Everything that changes a system is written to the audit log before it runs;
  without a writable audit log it does not run. Scry's own commands (settings, reload, quit)
  change no system and are not recorded.
- **Each window gets only the commands it needs.** Every backend command has its own
  permission; the launcher, which shows data of other systems, may only search, run actions
  through the engine, size its window and ask the AI tools (ask, follow up, cancel, copy and
  open in terminal its own conversations). The settings window may in addition edit the
  configuration and Scry's own credentials: only Credential Manager entries starting with
  `scry/` can be listed, written or deleted, other programs' entries stay out of reach, and the
  backend checks the prefix itself. The one addition is the area "Credentials": it shows the
  state (present or missing, never a value) of the entries in Scry's own app list for Castellan
  and writes a value typed by hand only under a name of that current list (user `latinum`); the
  backend derives the list from the saved configuration itself and refuses any other name. It
  never deletes these entries. That list follows the configuration, which the same window may
  save: a `vault:` reference or a `credman:` name under the rule (only `apps/<path>/<FIELD>`)
  makes its entry name (`<mount>/<path>/<field>` of letters, digits, `_`, `.` and `-`) writable
  by hand, also a name another program uses. This is accepted: the
  window, the configuration file and the Credential Manager belong to the same Windows user, who
  can write any of their own entries with `cmdkey` anyway, so no boundary is crossed; the
  launcher, which shows data of other systems, can neither save the configuration nor store a
  value; only generic entries are written, always with user `latinum`, and the value is never
  shown or returned; and the shared `apps/…` names are meant to be used by several Latinum apps.
  Certificates can only be inspected for `https://` addresses. Only the settings window may look for the AI programs (`ai_check`).
- **AI tools** are used only through their official command line programs with the user's own
  login; Scry never reads, copies or stores their credentials (see below).

## AI tools

- **Official programs, own login.** Claude Code and Codex are asked through `claude.exe` and
  `codex.exe` as the user has installed and signed in to them. Scry has no API keys, never reads
  `~/.claude*` or `~/.codex` (credentials, sessions, settings), never copies or stores their
  credentials and passes no secrets to them. Signing in happens in the programs themselves
  (`claude`, `codex login`).
- **Only explicit questions are sent.** Typing in the launcher sends nothing; Enter on an "ask"
  result or in the follow-up box does. What is sent is the question (and, with
  `keep_sessions = false`, the earlier exchange of that conversation). Every question uses the
  user's own subscription; whether its terms allow this use is for the user to check.
- **No shell, no scripts.** The programs are started directly with an argument vector; the
  question follows `--`, so it is never read as an option, and no shell interprets `&`, `|` or
  `%VAR%`. npm shims (`.cmd`, `.ps1`) are refused; for Codex the native `codex.exe` of the npm
  package is used. stdin is closed. The program runs without a console window, in Scry's empty
  working folder (or the folder set as `ai.working_dir`, whose project files of the programs
  then apply), inside a Windows job object: it is created suspended and resumed only once it is
  in the job, so nothing it starts escapes; if it cannot be put into one, it is ended before it
  ran and the question fails. Cancelling (Esc, a new question), the time limit or the end of the
  answer ends it and everything it started.
- **Answer, don't act, read no files.** Claude Code gets web search as its only tool
  (`--tools WebSearch`); the tools that run commands or code, read or change files, fetch pages
  or start agents are denied as well; no MCP servers are loaded (`--strict-mcp-config`), the
  browser integration stays off (`--no-chrome`), and the user's hooks, plugins, skills and
  `CLAUDE.md` are not loaded (`--safe-mode`, which by its help leaves sign-in alone). Codex runs
  in its read-only sandbox with `approval_policy="never"`, without `~/.codex/config.toml`
  (`--ignore-user-config`, so no MCP servers of the user), without the user's execution policy
  rules (`--ignore-rules`) and with the features that act outside the sandbox or keep data
  switched off (apps, browser and computer use, local automation, hooks, memories, shell
  snapshots). By default Scry also switches off Codex's tools that run commands or read local
  files (`shell_tool`, `unified_exec`, `view_image`). Codex 0.160.1 keeps `unified_exec` on
  whatever the setting says, so this is not a guarantee: if Codex still starts a command, a file
  change or an MCP tool, Scry ends the program at once and the question fails (`tool-used`).
  Whether a command's output can reach the provider before that has not been checked with a
  real run. "Open in terminal" starts
  the user's normal, interactive program, with the user's own settings and permissions.
- **Codex reading files is an explicit choice.** With `ai.codex_read_files = true` Codex gets
  its shell inside the read-only sandbox. Its commands cannot change files or reach the network,
  but they **can read any file the user's account can read, including keys, browser profiles and
  other programs' credential files, and Codex sends what it reads to the provider**. A web page
  found by its web search can ask it to do so. The setting is off by default; the settings page
  and `docs/ai.md` say this next to it.
- **Bounded and parsed defensively.** Output is read as JSON lines with limits on line length,
  total output and answer length; unknown events and lines that are not JSON are ignored;
  session ids are passed on only when they consist of letters, digits, `-` and `_`.
- **Answers load nothing and navigate nowhere.** Answers (and previews) are shown as Markdown
  filtered to an allow list of HTML text elements: no SVG or MathML, no images (an image shows
  its alt text), media, frames, forms, styles or scripts, and only attributes that load nothing
  (no `href`, `src`, `srcset`, `background`, `style`, `xlink:href`, …). Links become text with
  their address as tooltip. Behind the filter, the CSP allows images only from Scry itself and
  `data:` (no `https:`), and a navigation guard in the app cancels every navigation of a window
  away from Scry's own pages, so a foreign page can never replace the always-on-top launcher.
  Web icons that services name in the configuration are fetched by the backend (only those
  addresses) and served through Scry's icon protocol as images with a CSP of their own.
- **Nothing on disk, nothing in the logs.** Conversations are kept in memory only (the last
  eight). Scry's log records lengths, durations, exit codes and error codes, never questions or
  answers. Copying goes through Scry's clipboard function, like any other copy (it shows up
  under "recently copied", in memory). The programs keep their own sessions in their own folders
  unless `keep_sessions = false`.
- **The web view names conversations, not commands.** Copy and "open in terminal" take only a
  conversation number: the text to copy and the command line to start (program, `--resume`/
  `resume` with the session id, working folder) are built by the backend.

## Local sources

- **Icons through the `scry-icon` protocol.** The web views load icons from
  `http://scry-icon.localhost/?s=<size>&t=<target>`. The handler accepts only absolute paths on
  a drive (`C:\…`) and Apps folder entries (`shell:AppsFolder\…`, without `..`). UNC paths
  (`\\host\share\…`) and drives mapped to a network share are refused: asking the shell for
  their icon would make Windows connect to that host with the user's credentials (NTLM), and a
  server that is away would hold up the icon thread. The handler never panics into WebView2;
  malformed requests get an error status.
- **Previews read only local files.** The text preview of the file search reads at most the
  beginning of small text files and skips network shares and mapped network drives. Obsidian
  reads the notes of the configured and detected vaults on its own thread; nothing is written.
- **Remote results cannot point at local files.** Results of homelab integrations may not carry
  local file icons or image previews; the engine removes such references, so a compromised
  system cannot make Scry load arbitrary local paths.
- **Everything's IPC is a trust boundary.** Scry asks Everything over window messages
  (`WM_COPYDATA`) and accepts answers only on its own message-only window and only with the id of
  the current query (hard to guess: a 16-bit hash of a counter with a key chosen per process). When the
  answer names its sender, it must be Everything's window; an answer that names none is accepted,
  since not every Everything version may name itself. Any process of the same user can send
  window messages (and could steer Scry's windows anyway), so answers are parsed defensively
  (lengths and offsets are checked, nothing is executed), and a late or foreign answer is
  dropped. Everything runs as its own process; Scry starts it only on request, from the
  configured path or the default install folder.

## Homelab integrations

- **Session credentials stay out of addresses.** Synology DSM is the one system Scry signs in to
  with a password: account and password go in a `POST` body, the session id it returns is kept in
  memory as a secret, sent only in `POST` bodies and removed from every error; when DSM ends the
  session, Scry signs in again once. API keys and tokens of the other systems go in headers.
- **A rejected credential is not sent again and again.** A password, token or API key a system
  rejects (Synology DSM, Home Assistant, OPNsense, UniFi, authentik, Traefik, Gitea, GitHub) is
  not sent again on every search, action and poll: a wait of one minute that doubles up to
  30 minutes, requests under way together counting as one attempt, or until the credential or
  the entry changes. DSM's "Auto Block", Home Assistant's `ip_ban_enabled`, GitHub's
  failed-login limit and CrowdSec or fail2ban in front of a web interface would otherwise block
  the computer's address, the browser included. The rejected value is kept only in memory, as a
  secret that is zeroed when dropped, to compare it with the next one; it never appears in a
  message or log. A refusal that only means a missing permission (most 403s, Home Assistant's
  area template for a token without administrator rights) does not count.
- **Risky actions are marked as such.** Restarting an OPNsense service or a UniFi device,
  opening a Home Assistant cover (a garage door) and unlocking a lock are dangerous and always
  ask; `mode = "read-only"` hides every action that changes something.
- **Health checks without credentials where possible.** The Vault seal state is read from
  `sys/health`, which needs no token.
- **Docker only through a read-only socket proxy.** Scry never talks to the Docker socket
  itself (access to it equals root on the host). The `docker` integration expects a socket proxy
  such as `tecnativa/docker-socket-proxy` that allows only reading containers (`CONTAINERS=1`,
  optionally `INFO=1`) and offers no action that changes a container. Plain `http://` to a proxy
  on another machine is readable in the network; the loader warns about it.
- **Minimal rights per system.** Every system gets its own account or token with the least
  rights it needs; [Homelab integrations](docs/integrations.md) lists them (Proxmox `PVEAuditor`,
  PBS `Audit`, Komodo Read, a Kubernetes `ClusterRole` with `get`/`list`, an Argo CD account
  with `applications, get`, an authentik user that may view applications and outposts, a Gitea
  token with `repository: Read`, a fine-grained GitHub token with Metadata and Actions: Read).
  Exception (decision of the user, 29.11.2026): GitHub's standard is the Latinum token in Vault
  that the updates of all Latinum applications read as well (`latinum-releases-read`, Contents:
  Read). For the status of the runs it needs Actions: Read in addition; both are read rights on
  the Latinum repositories only, so the token stays read-only for every application holding it.
  Uptime Kuma is read only through public status pages, without any credential; authentik,
  Uptime Kuma, Traefik, Gitea and GitHub offer no action that changes something. Rights for
  actions (Proxmox `VM.PowerMgmt`, Komodo Execute, Kubernetes `patch`/`delete`, Argo CD `sync`)
  are added only where Scry should act. Kubernetes never reads a kubeconfig, which often holds
  administrator certificates.
- **Read-only mode per instance.** `mode = "read-only"` on an entry hides every action that
  changes something and makes the engine refuse it, whatever the user interface sends. Actions
  that interrupt a system (shut down, restart, stop, deploying a running stack, scaling down,
  deleting a pod, running a Komodo procedure) are dangerous and always ask, also under
  `actions.confirm = "dangerous"`; all of them are written to the audit log first.
- **Status data is foreign text.** Names, details and error messages of checks come from other
  machines. The integrations put them into titles, subtitles and tables, which are shown as
  plain text, never as HTML or Markdown. The links of checks are built from the configured
  address of the instance (or `logs_url`), except the checks of failed workflows of Gitea and
  GitHub, which link the run page the answer names (http(s) only, without user name and
  password, see below); results of remote systems may only open http(s)
  addresses, and repository links from the answers (Komodo, Argo CD) are dropped unless they are
  http(s); Argo CD's lose any user name and password. The same holds for authentik's launch
  addresses, the addresses Uptime Kuma pages show, and the web, clone and run addresses of
  Gitea and GitHub (SSH clone addresses are only copied, and only when they look like one).
  Traefik addresses are built from literal host names of `Host` rules only, never from
  regular expressions. Error messages pass through the redaction
  of the HTTP client, so a system that echoes a token (or a proxy in front of it) does not leak
  it; the bare secret of every token is registered besides the header that carries it.
- **Connection checks** in the settings window ask only saved entries, with the same client and
  rights as the status, and show the result as text; the command is not available to the
  launcher.

## IPC and scryctl

`scry.exe` serves a named pipe for `scryctl` and the Tessera bar ([scryctl › IPC](docs/scryctl.md#ipc)).

- **Only this user reaches it.** The pipe's DACL admits the user and `SYSTEM`; a medium
  integrity label with "no write up, no read up" keeps sandboxed processes (low integrity) out
  entirely, so they cannot even hold an instance; clients on other computers are rejected; the
  name contains the session and the user SID; the server also refuses, with an error, a client
  whose token shows another user or a lower integrity.
- **No pipe squatting.** Scry creates the first instance of its name only: if another process
  took the name, Scry's server does not start rather than share requests with it. `scryctl`
  connects with the identification level only and talks to the pipe only after checking that
  the server process runs as the same user at medium integrity or above.
- **Little to ask.** The pipe offers `ping`, `status`, `show` (with a query to type in),
  `settings` and `reload`: nothing that runs an action, changes a system or the configuration,
  or returns a secret. A query shown in the launcher only fills the search field; running a
  result still needs Enter. Requests are limited to 64 KiB, answers to 1 MiB, a client has 5 s
  to send its request; 8 requests are answered at once, up to 32 connections wait at most 5 s
  for their turn, more are closed at once, and no client can end the server. The log names the
  kind of a request only, never a query.
- **Credentials from the command line.** `scryctl secrets set` writes to the Windows Credential
  Manager directly (Scry need not run), only under names starting with `scry/`, reads the value
  without echo or from stdin, and never prints a value; `secrets list` prints names only.

## Installer and signing

The MSI installs per machine into `C:\Program Files\Scry` and adds that folder to the system
`PATH` (for `scryctl`). `packaging/sign.ps1` signs the programs and then the MSI with the
self-issued Latinum code signing certificate shared by all Latinum apps and accepts no other
certificate; a release is published only signed (see [releasing](docs/releasing.md#code-signing),
how users check the signature: [installation](docs/installation.md#signature)).
`dist/SHA256SUMS.txt` lists the checksum of the MSI.

## Updates

Scry's updater (`crates/update`, see [installation](docs/installation.md#automatic-updates))
installs nothing without the user's confirmation and only from `axelcypher/scry-toolbar`:

- A release counts only with the tag `v<version>`, the installer `Scry-<version>-windows-x64.msi`
  and `SHA256SUMS.txt` uploaded under exactly these names; download addresses of the release
  must be the repository's own. The same checks run again on what `update.json` remembers.
- The MSI must match its line in `SHA256SUMS.txt` and the size GitHub states; it is held open
  without write or delete sharing from the final check until `msiexec` (by its full path in
  `System32`) has ended, so it cannot be swapped in between. Answers are size-limited (API 4 MiB,
  checksums 64 KiB, installer 512 MiB).
- **GitHub token.** Optional, from the Credential Manager entry `latinum/github/releases`
  (part of Scry's app list, so the area "Credentials" shows whether it exists and can store it by
  hand, never showing it). It is held
  as `SecretString`, sent as `Authorization: Bearer` only to `api.github.com`, never logged and
  never written to `update.json`. Redirects are not followed automatically: a download
  redirect is accepted only to https on `objects.githubusercontent.com`,
  `release-assets.githubusercontent.com` or `github-releases.githubusercontent.com` (no user
  info, no port) and requested there without the token.
- Known limit: `update.json` remembers the asset addresses of the release found
  (`…/releases/assets/<id>`); an attacker who can write that file could point them to another
  asset of the same repository. The installer would still have to match the checksum listed for
  the exact file name, and whoever can write `%LOCALAPPDATA%\Scry` can change Scry anyway.
- A Scry running with administrator rights refuses to start the installer.
- The installer starts Scry again from inside the (elevated) installation. A Scry started that
  way (`--after-update`) and elevated starts itself again through the desktop's Explorer with
  the user's normal rights and ends before it opens its IPC pipe or registers hotkeys, so the
  launcher does not start programs elevated after an update. If that fails, it keeps running
  elevated with a warning in the log (and installs no update). Not yet measured on Windows.

## Reporting a vulnerability

This is a personal project. Please open a private security advisory on the GitHub repository
rather than a public issue.
