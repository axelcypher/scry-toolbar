# Roadmap

Every phase ends with an independent review (see [reviews/README.md](reviews/README.md)); a phase
is done at a grade of 8.5 or better.

| Phase | Scope |
|---|---|
| 1 – Foundation | Workspace, lints, CI; `scry-common`, `scry-config` (model, validation, schema, reload), `scry-secrets` (Credential Manager, Vault, env), `scry-net` (HTTP client, TLS pinning, retries), `scry-core` (model, routing, ranking, frecency, streaming search, action policy, audit log). |
| 2 – Launcher shell | Tauri app, Svelte UI (launcher, action panel, preview, settings), global hotkey, focus handling, fullscreen detection, tray, autostart, single instance, themes (light/dark/system, accent, Mica), German and English UI. |
| 3 – Local sources | Everything (files), applications (Start menu, UWP), Obsidian vault, calculator and unit conversion, web search shortcuts, system commands, open windows, recently copied results (Scry's own copies, in memory; the system clipboard history stays `Win+V`). |
| 4 – Infrastructure | Status hub; Proxmox VE, Proxmox Backup Server, Komodo, Docker (read-only socket proxy), Glances, Kubernetes (k3s), Argo CD. |
| 5 – Network, home and services | Home Assistant, OPNsense, UniFi Network, Synology DSM, HashiCorp Vault (seal state), Authentik, Uptime Kuma, Traefik (route discovery), Gitea, GitHub, service catalogue with HTTP health checks. |
| 6 – AI | Claude Code and Codex through their CLIs: ask, stream, continue, copy, open in terminal. |
| 7 – Status IPC, release | Named pipe protocol and `scryctl`, Tessera bar widget contract, installer (MSI), signing hook, docs, release workflow. |

**State (2026-10-16):** all seven phases passed their reviews (latest grades in
[reviews/README.md](reviews/README.md)); the fixes after the last reviews are listed there under
"Offene Punkte" as "Nachtrag ohne Review". Phase 7 was paused for a day of trying the app and
then finished:
`scry-ipc` (named pipe), `scryctl`, the Tessera bar widget through `scryctl status --bar`, the
MSI with `scryctl` on `PATH`, the signing hook and the release workflow
([installation](installation.md), [releasing](releasing.md)).

## Integration inventory

Taken from the owner's homelab documentation. Concrete hosts live only in the user's config.

| System | API | Search | Actions | Status |
|---|---|---|---|---|
| Proxmox VE (cluster) | REST, API token | nodes, VMs, containers, storage | start, shutdown, stop, reboot, console, open | node and guest state, load |
| Proxmox Backup Server | REST, API token | datastores, backup groups | open | datastore usage, last backup age, failed tasks |
| Komodo | REST (`/read`, `/execute`), API key | servers, stacks, deployments, procedures | deploy, start, stop, restart stack; run procedure | server and stack state |
| Docker socket proxy | Docker Engine API (read-only) | containers per host | open logs in browser link | container health |
| Glances | REST v4 | hosts | open | CPU, memory, disk thresholds |
| Kubernetes (k3s) | API server, service account token (no kubeconfig files) | nodes, namespaces, deployments, statefulsets, daemonsets, pods with problems, ingresses | rollout restart, scale, delete pod, open ingress | node readiness, workload replicas, failing pods |
| Argo CD | REST, token | applications | sync, refresh, open | sync and health state |
| Home Assistant | REST, long-lived token | entities (with areas), scripts, scenes, automations | toggle, turn on/off, brightness, run script/scene, trigger, set temperature, covers, locks, vacuums | selected entities, updates (repairs need the WebSocket API: open) |
| OPNsense | REST, key + secret | interfaces, gateways, services | restart or start service, open | gateways, firmware updates |
| UniFi Network | Integration API (local), API key | devices, clients | restart device, open | device state, offline APs |
| Synology DSM | Web API, account + password | shares, volumes | open File Station / Storage Manager | volume and disk health |
| HashiCorp Vault | `sys/health` (no token) | the server | open UI | sealed / standby / ok |
| authentik | REST v3, token | applications, outposts | open launch URL or admin | outpost health (not connected, outdated) |
| Uptime Kuma | public status page JSON (no login) | monitors of the configured pages | open page or address | monitor state |
| Traefik | REST (`/api/http/routers`, `/services`) | routers → service catalogue (plain `Host` rules) | open, open dashboard | router errors, failing servers |
| Gitea / GitHub | REST, token (GitHub: ETag, rate limit) | repositories | open (repository, Actions, issues, PRs), copy clone URL | failed default-branch workflow runs |
| Service catalogue | HTTP(S) health checks | every bookmarked app | open, copy URL | reachability, TLS expiry |
| Twitch | Helix API, device code sign-in (`user:read:follows`) | followed channels that are live | open, chat, copy URL, open in Streamlink or Cavea (a setting per way to open) | none |
