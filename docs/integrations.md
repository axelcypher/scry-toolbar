# Homelab integrations

Each system is an entry under `[[integrations.<type>]]` in `scry.toml` (or in the settings,
section *Integrations*). An entry becomes a **source of results** with its own keyword and, where
the system reports health, part of the **status overview**. Credentials are references
(`credman:`, `vault:`, `env:`), never values; see [Secrets](configuration.md#secrets).

Common keys of every entry: `name`, `url`, `enabled`, `keyword`, `mode` (`"read-only"` hides
and refuses every action that changes something), `poll_interval`, `timeout` and `tls` (own CA
or a pinned fingerprint for self-signed certificates, see [TLS](configuration.md#tls)).

| Type | Keyword | Results | Actions | Status |
|---|---|---|---|---|
| `services` | `web` | web applications | open, copy address | HTTP reachability |
| `proxmox` | `px` | nodes, VMs, containers, storage | open, console, start, shut down, reboot, stop | nodes, storage use, HA errors |

Results of these systems come from other machines: they can only open web addresses (no
programs, no local files, no file icons), and actions that change something follow
[`actions.confirm`](configuration.md#actions) (dangerous ones always ask) and are written to the
audit log before they run.

## Status overview

The status of every system is polled in the background, each on its own interval
(`poll_interval`, at least 10 s), and again when the launcher opens. A change to worse counts
only when two polls in a row see it, so a single slow answer is no outage; a recovery counts at
once. The launcher shows a status line under the search box (`appearance.status_line`):
everything fine, or the number of problems with the worst one; a click lists the problems
(`!`). `!` alone lists what needs attention, `! text` searches every check. The tray tooltip
names the number of problems.

## Web applications (`services`)

```toml
[[integrations.services]]
name = "photos"
url = "https://photos.example.internal"
aliases = ["immich"]
health = { path = "/api/server/ping", expect_status = [200] }
```

Every entry is a result (title, description, aliases and tags are searched); Enter opens it.
With a health check (on unless `health.enabled = false`), the address plus `health.path` is
requested on every poll: a status of 200–399 (or one of `expect_status`) is up, an answer slower
than 3 s is degraded, anything else is down. A login page answering 401 counts as up when
`expect_status` lists 401.

## Proxmox VE (`proxmox`)

```toml
[[integrations.proxmox]]
name = "cluster"
url = "https://pve.example.internal:8006"
token_id = "scry@pve!launcher"
token_secret = "credman:scry/proxmox"
tls = { fingerprint_sha256 = "…" }   # for the self-signed certificate
```

Finds nodes, VMs, containers (by name, ID, node and tag) and storage; templates only with
`include_templates = true`. Enter opens the object in the Proxmox web interface; further
actions open the console (noVNC for VMs, xterm.js for containers and node shells) and, for
guests, start, resume, shut down, reboot and stop. The status reports offline nodes, storage
from 90 % use, and guests whose high availability failed.

**Token.** Create an API token (Datacenter → Permissions → API Tokens) and give it the role
`PVEAuditor` on `/` for searching and the status. For actions, add `PVEVMUser` (or a role with
`VM.PowerMgmt` and `VM.Console`) on the VMs or pools Scry may control. Without privilege
separation the token has the user's rights.
