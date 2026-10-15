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
  web addresses. Read-only modes are enforced in the engine (also when forced by the
  configuration). Actions that need confirmation run only with a one-time token bound to that
  item and action. Everything that changes a system is written to the audit log before it runs;
  without a writable audit log it does not run. Scry's own commands (settings, reload, quit)
  change no system and are not recorded.
- **Each window gets only the commands it needs.** Every backend command has its own
  permission; the launcher, which shows data of other systems, may only search, run actions
  through the engine and size its window. The settings window may in addition edit the
  configuration and Scry's own credentials: only Credential Manager entries starting with
  `scry/` can be listed, written or deleted, other programs' entries stay out of reach, and the
  backend checks the prefix itself. Certificates can only be inspected for `https://`
  addresses.
- **AI tools** are used only through their official command line programs with the user's own
  login; Scry never reads, copies or stores their credentials.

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

## Reporting a vulnerability

This is a personal project. Please open a private security advisory on the GitHub repository
rather than a public issue.
