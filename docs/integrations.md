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
| `proxmox` | `px` | nodes, VMs, containers, storage | open, console, start, shut down, reboot, stop | nodes with CPU and memory load, storage use, HA guests |
| `pbs` | `pbs` | datastores, backup groups | open, copy name or ID | datastore use, overdue backups, failed tasks |
| `komodo` | `ko` | servers, stacks, deployments, procedures | open, open repository, deploy, start, restart, stop, pull, run | servers, stacks and deployments, failed procedures |
| `docker` | `dk` | containers | open logs, copy name or ID | unhealthy (degraded), restarting or dead (down) containers, running count |
| `glances` | `gl` | the host | open, copy host name | CPU, memory, file systems |
| `kubernetes` | `k8s` | nodes, workloads, ingresses, pods with problems | open ingress hosts, copy name or `kubectl logs` command, rollout restart, scale, delete pod | node readiness, ready replicas, pods with problems |
| `argocd` | `argo` | applications | open, open repository, copy name, sync, refresh | health, sync state, last operation |
| `homeassistant` | `ha` | entities, scripts, scenes, automations | toggle, turn on/off, brightness, run, trigger, temperature, cover and lock actions, open, copy ID | the API, selected entities, pending updates |
| `opnsense` | `fw` | interfaces, gateways, services | open, copy IP, restart or start a service | gateways, firmware updates |
| `unifi` | `unifi` | devices, clients | open, copy IP or MAC, restart a device | adopted devices |
| `synology` | `nas` | shares, volumes | open in File Station or Storage Manager, open DSM, copy network path | volumes, drives |
| `vault` | `vault` | the server | open, copy address | seal state |
| `authentik` | `auth` | applications, outposts | open the launch address or the admin interface, copy address or name | outpost health |
| `uptime_kuma` | `kuma` | monitors of public status pages | open the status page or the address, copy | one check per monitor |
| `traefik` | `traefik` | HTTP routers as a service catalogue | open the address or the dashboard, copy address or rule | router errors, failing servers |
| `gitea` | `git` | repositories | open repository, Actions, issues, pull requests; copy clone URL | failed workflow runs |
| `github` | `ghub` | repositories | open repository, Actions, issues, pull requests; copy clone URL | failed workflow runs, rate limit |

Results of these systems come from other machines: they can only open web addresses (no
programs, no local files, no file icons), and actions that change something follow
[`actions.confirm`](configuration.md#actions) (dangerous ones always ask) and are written to the
audit log before they run.

## Standard paths of the credentials

A credential field left empty reads the Windows Credential Manager entry named after the type's
standard path in Vault (mount `apps`): `<mount>/<path>/<FIELD>`, e.g.
`apps/server/proxmox/api-scry/TOKEN_SECRET`. Castellan fills these entries from Vault using
Scry's app list; without Castellan, store them on the settings page "Credentials". The empty
field shows the Vault source as its placeholder ("Default: apps/server/proxmox/api-scry#TOKEN_SECRET");
the entry name with `/` appears only on the page "Credentials". A reference in the field replaces
the standard ([Secrets](configuration.md#secrets)). `{name}` is the name of the instance; a name
that cannot be part of a path (spaces, `.`, `..`) has no standard.

| Type | Path | Fields (configuration → Vault) |
|---|---|---|
| `proxmox` | `server/proxmox/api-scry` | `token_id` → `TOKEN_ID`, `token_secret` → `TOKEN_SECRET` |
| `pbs` | `server/pbs/api-scry` | `token_id` → `TOKEN_ID`, `token_secret` → `TOKEN_SECRET` |
| `komodo` | `server/komodo/api-scry` | `api_key` → `API_KEY`, `api_secret` → `API_SECRET` |
| `kubernetes` | `server/{name}/api-scry` | `token` → `TOKEN` |
| `argocd` | `server/argocd/api-scry` | `token` → `TOKEN` |
| `homeassistant` | `server/home-assistant/api-scry` | `token` → `TOKEN` |
| `opnsense` | `server/opnsense/api-scry` | `api_key` → `API_KEY`, `api_secret` → `API_SECRET` |
| `unifi` | `server/unifi-network/api-scry` | `api_key` → `API_KEY` |
| `synology` | `server/{name}/api-scry` | `username` → `USERNAME`, `password` → `PASSWORD` |
| `authentik` | `server/authentik/api-scry` | `token` → `TOKEN` |
| `gitea` | `server/gitea/api-scry` | `token` → `TOKEN` |
| `github` | `extern/github/latinum-releases-read` | `token` → `TOKEN` |
| `twitch` | `windows/scry/oauth` | `client_id` → `CLIENT_ID` (no secret; the sign-in stays local) |

GitHub tokens always live under `extern/github/<purpose>` with the field `TOKEN` (Homelab's Vault
schema). Scry uses the Latinum token in Vault that the updates read as well
(`latinum-releases-read`, Castellan fills it into a second entry under the rule); it reaches the
repositories it was made for, and the status needs **Actions: Read** on it, see [GitHub](#github).

Glances, Traefik (optional basic authentication), Docker, Vault servers, Uptime Kuma and web
applications have no standard; Twitch keeps its sign-in locally (only its Client ID has a
standard). The table lives in one place,
`crates/config/src/standard.rs`; the schema takes its values from there for the settings window
(`x-standard`). The update token is always part of the app list:
`latinum/github/releases` from `apps/extern/github/latinum-releases-read#TOKEN`.

```toml
# Everything from the standard entries apps/server/proxmox/api-scry/TOKEN_ID and …/TOKEN_SECRET.
[[integrations.proxmox]]
name = "cluster"
url = "https://pve.example.internal:8006"
```

## Status overview

The status of every system is polled in the background, each on its own interval
(`poll_interval`, at least 10 s), and again when the launcher opens. A poll asks the system
once, without retries, and always fetches anew what the status needs (OPNsense and UniFi leave
the lists only the search needs, such as services or clients, to the search). A change to worse
counts only when two polls in a row see it, so a single slow answer is no outage; that holds as
well for a check that only appears with a problem (a restarting container, a pod in
`CrashLoopBackOff`, an overdue backup group) once the system has answered before. A recovery
counts at once. The launcher shows a status line under the search box
(`appearance.status_line`): everything fine, or the number of problems with the worst one; a
click lists the problems (`!`). `!` alone lists what needs attention (problems, and checks or
systems whose state is unknown), `! *` every check with the problems first, `! text` searches
every check. The tray tooltip names the number of problems. When one part of a system fails to
answer once, what it held last time stays in place (marked as not readable), so its confirmed
problems do not vanish with a single failed request. A part is taken over only for a limited
time after its last real answer (taking it over again does not make it younger); after that
only the gap is reported. Search results from such a part carry the badge *stale*; parts that
answered this time do not.

**How long an old answer is kept.** One rule holds for everything a system takes over from an
earlier answer: ten times the system's cache time, at most 15 minutes. It applies to the whole
list the search shows while the system does not answer, to the parts of a list (a namespace's
pods, one of Komodo's lists, an owner's repositories, a datastore's backup groups) and to what
only the status polls read (workflow verdicts of Gitea and GitHub, the firmware check of
OPNsense, the health of authentik's outposts). The cache times: 10 s (Docker, Glances, Home
Assistant), 15 s (Proxmox VE, Kubernetes, Komodo, Argo CD, Vault), 30 s (PBS, OPNsense, UniFi,
Uptime Kuma, Traefik), 60 s (Synology, authentik, Gitea) and 120 s (GitHub, so 15 minutes
there).

When one part of a system cannot be read (a datastore that is not mounted, a Kubernetes
namespace the account may not see, one of Komodo's lists), that part is reported as a check of
its own and everything else stays searchable and checked; only when nothing answers is the whole
system unreachable.

The search keeps the last answer of a system for that time while the system does not answer,
also after a failed status poll; such results carry the badge *stale*. Only the lists that show
an old answer are marked: when a poll cannot read OPNsense's gateways or UniFi's devices, those
are stale, not the services or clients the search read just before.

**Rejected credentials.** A password, token or API key the system rejects is not sent again on
every search, action and poll (Proxmox VE, Proxmox Backup Server, Komodo, Kubernetes, Argo CD,
Synology DSM, Home Assistant, OPNsense, UniFi, authentik, Traefik, Gitea and GitHub): the error is shown at once, without asking the system, for a minute
and then twice as long after each further rejection, up to 30 minutes. Requests that were
already under way together (a search and a poll, two lists fetched at once) count as one
attempt. A changed credential in the Credential Manager, or a changed entry in the
configuration, is tried at once. Rejected means HTTP 401, the DSM sign-in codes for a wrong
password (for Kubernetes only the 401: its 403 says that the token's role lacks a permission),
and the 403 that authentik answers an invalid or expired token with ("Token
invalid/expired") and GitHub its failed-login limit with ("Maximum number of login attempts
exceeded"); any other 403 only means the credential lacks a permission for that request.
Systems and the tools in front of them (DSM's Auto Block, Home Assistant's `ip_ban_enabled`,
GitHub, CrowdSec or fail2ban before Traefik or a web interface) block an address after a series
of failed sign-ins, and would otherwise lock the computer out, the browser included.

An entry that cannot be set up (for example a `tls.ca_file` that holds no valid certificate) is
left out; the reason is shown on its card in the settings (*Integrations*), under *Diagnostics*
and in the launcher's notice about configuration errors. **Check connection** on the card asks
the saved entry once, as a status poll would, and shows what it reported or why it failed; save
first, the check uses the saved configuration (disabled entries can be checked too).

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
requested on every poll: a status of 200–399 is up; with `expect_status`, exactly the listed
codes are up instead (the range no longer applies). An answer slower than 3 s is degraded,
anything else is down. A login page answering 401 counts as up when `expect_status` lists 401.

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
guests, start, resume, shut down, reboot and stop. The status reports every node (offline is
down; a CPU or memory load from 90 % is degraded, the detail names both), storage from 90 % use,
guests whose high availability failed (`error`, `fence`: down) and guests that high
availability should run (`started`) but that do not run (degraded). Guests stopped on purpose
are no problem; Scry does not read each guest's `onboot` setting, which would cost one request
per guest.

**Token.** Create an API token (Datacenter → Permissions → API Tokens) and give it the role
`PVEAuditor` on `/` for searching and the status. For actions, add `PVEVMUser` (or a role with
`VM.PowerMgmt` and `VM.Console`) on the VMs or pools Scry may control. Without privilege
separation the token has the user's rights.

## Proxmox Backup Server (`pbs`)

```toml
[[integrations.pbs]]
name = "backup"
url = "https://pbs.example.internal:8007"
token_id = "scry@pbs!launcher"
token_secret = "credman:scry/pbs"
datastores = ["main"]        # all when empty
max_backup_age = "26h"       # 1h–30d
tls = { fingerprint_sha256 = "…" }
```

Finds datastores (with their use and number of backup groups) and backup groups (by ID,
`type/ID`, datastore and comment, with the age of the newest snapshot). Enter opens the datastore in
the PBS web interface; further actions copy the name or the group ID. PBS has no actions that
change something. The status reports datastores from 90 % use or with an error, backup groups
whose newest snapshot is older than `max_backup_age`, and the tasks that failed in the last
24 hours. The backup groups are read per datastore: one that cannot be read is down with the
server's reason, and the other datastores and their groups stay as they are. A state chosen on
purpose is unknown instead of down: no right on this datastore (HTTP 403), or PBS's own message
for a removable datastore that is not mounted or for maintenance mode (only the server's
message counts, not the rest of the error). The groups such a datastore had last time stay
searchable (marked *stale*) but are not judged: an old list does not turn into overdue backups.

**Token.** Create an API token (Configuration → Access Control → API Token) and give it the role
`Audit` on `/` (or `DatastoreAudit` on the datastores plus `Audit` on `/system/tasks`).

## Komodo (`komodo`)

```toml
[[integrations.komodo]]
name = "home"
url = "https://komodo.example.internal"
api_key = "credman:scry/komodo-key"
api_secret = "credman:scry/komodo-secret"
```

Finds servers, stacks, deployments and procedures (by name; stacks and deployments also by
server and image, stacks by service and repository). Enter opens the
object in Komodo; stacks with a repository also open it. Depending on the state, stacks and
deployments can be deployed, started, restarted, stopped and their images pulled; procedures can
be run. Restart, stop and run are dangerous and always ask; so is deploying a stack or deployment
that runs, since it recreates the containers (deploying one that is down only starts it). The
status reports servers that are not ok, stacks and deployments that are unhealthy (degraded:
some services run, or a health check fails, as with Docker), restarting or dead (down), and
failed procedures; stopped stacks are stopped on purpose and no problem. A list that cannot be
read is an *unknown* check (for example "Procedures: not readable: …"), the others stay.

**Key.** Create an API key in Komodo (Settings → API keys). It has the rights of its user; a user
with **Read** on the resources is enough for searching and the status. For the actions, the user
needs **Execute** on the stacks, deployments and procedures Scry may deploy, start, restart,
stop, pull or run (Write is not needed); with Read only, set `mode = "read-only"` so the actions
are not offered.

## Docker (`docker`)

```toml
[[integrations.docker]]
name = "docker-01"
url = "http://docker-01.example.internal:2375"
logs_url = "https://logs.example.internal/container/{short_id}"   # optional, e.g. Dozzle
```

Scry talks to the Docker Engine API through a **read-only socket proxy** (for example
`tecnativa/docker-socket-proxy` with `CONTAINERS=1` and, for the counts, `INFO=1`), never to the
socket itself. Finds containers by name, image, Compose project and service. With `logs_url`
(placeholders `{name}`, `{id}`, `{short_id}`), Enter opens the container's logs; further actions
copy the name or the ID. There are no actions that change a container. The status reports
containers whose health check fails (degraded: they still run, as Komodo reports an unhealthy
stack), containers that are restarting or dead (down), and one check with how many containers
run.
Plain `http://` is readable by everyone in the network; the loader warns unless the proxy is on
the same machine.

## Glances (`glances`)

```toml
[[integrations.glances]]
name = "nas"
url = "http://nas.example.internal:61208"
username = "glances"               # only if Glances runs with --password
password = "credman:scry/glances"
cpu_warn = 90
memory_warn = 90
disk_warn = 90
```

Glances runs in web server mode (`glances -w`, REST API v4). The host is one result with CPU,
memory, load, uptime and the file systems in the preview; Enter opens the Glances web interface.
The status reports CPU, memory and every real file system (no squashfs, overlay or tmpfs) as
degraded from the thresholds in percent.

## Kubernetes (`kubernetes`)

```toml
[[integrations.kubernetes]]
name = "k3s"
url = "https://k3s.example.internal:6443"
token = "credman:scry/k8s"
namespaces = ["apps", "media"]    # all when empty
tls = { ca_file = 'C:\ProgramData\scry\k3s-ca.pem' }   # or fingerprint_sha256
```

Scry uses only the API server address, the bearer token and the `tls` table; it never reads a
kubeconfig: those files often hold administrator client certificates, and Scry keeps credentials
only in its secret stores (a service account token, see below, is the way in). Finds nodes (by
name, role and internal IP), Deployments, StatefulSets and DaemonSets (by name, namespace and
kind) and ingresses (by name, namespace, host and class). With the keyword, pods with a problem
are listed too: a container in `CrashLoopBackOff`, `ImagePullBackOff` or a similar state, a
failed pod, a pod pending for more than 5 minutes, or more than 5 restarts with the last one
within the hour. The namespaces are results then as well, with their number of workloads and
ingresses and a badge for pods with problems; Enter steps into one (`k8s apps `). Ingresses open
their hosts (`https://` when the host is listed under `tls`); workloads and pods copy their name
or a `kubectl -n <namespace> logs …` command.

Actions: rollout restart of a workload (dangerous, like `kubectl rollout restart`), scaling a
Deployment or StatefulSet by one (down is dangerous, never below 0), and deleting a pod with a
controller so it is replaced (dangerous). With `mode = "read-only"` none of them is offered.
The status reports every node (not ready is down), every workload (ok with all replicas ready,
degraded with some, down with none; scaled to 0 is ok) and pods with a problem (degraded).
Finished pods (`Succeeded`) are not asked for (`fieldSelector=status.phase!=Succeeded`): they
are never a problem, and completed jobs would fill the list; a namespace that only holds
finished pods is therefore no result of its own.

With `namespaces`, the namespaced lists are read per namespace, so the account only needs a
`Role` there; nodes are left out when the account may not list them. A namespace (or, without
`namespaces`, a resource) the account may not read is an *unknown* check named after it, with
the lists that failed; the other namespaces stay searchable and checked.

**Token.** A service account with read access, for example:

```yaml
apiVersion: rbac.authorization.k8s.io/v1
kind: ClusterRole
metadata:
  name: scry-read
rules:
  - apiGroups: [""]
    resources: [nodes, pods]
    verbs: [get, list]
  - apiGroups: [apps]
    resources: [deployments, statefulsets, daemonsets]
    verbs: [get, list]
  - apiGroups: [networking.k8s.io]
    resources: [ingresses]
    verbs: [get, list]
```

Bind it to the account (`kubectl create clusterrolebinding scry-read --clusterrole=scry-read
--serviceaccount=scry:scry`) and create a token (`kubectl -n scry create token scry
--duration=8760h`, or a `kubernetes.io/service-account-token` secret for one that does not
expire). For the actions, add `patch` on `deployments`, `statefulsets`, `daemonsets`,
`deployments/scale` and `statefulsets/scale`, and `delete` on `pods`.

## Argo CD (`argocd`)

```toml
[[integrations.argocd]]
name = "gitops"
url = "https://argocd.example.internal"
token = "credman:scry/argocd"
```

Finds the applications the account may see (by name, project, target namespace and path or
chart), with their sync and health state. The list asks only for the fields Scry reads
(`fields=`), not for the resource trees and the history of every application. Enter opens the application in the Argo CD web
interface; further actions open the repository (http(s) only, without credentials), copy the
name, **sync** (without pruning) and **refresh** (compare with Git again). Sync and refresh change
the server's state and are not offered with `mode = "read-only"`. Applications in other
namespaces than Argo CD's own (apps in any namespace) are addressed with their namespace.

The status has one check per application: degraded or missing resources are down; a failed last
operation, a difference to Git (`OutOfSync`) or a rollout in progress (`Progressing`) are
degraded, so they count only when they last two polls; healthy (or suspended) and synced is ok.

**Token.** Add a local account with the `apiKey` capability (`accounts.scry: apiKey` in
`argocd-cm`), allow it to read applications in `argocd-rbac-cm`
(`p, scry, applications, get, */*, allow`; for sync also `p, scry, applications, sync, */*,
allow`) and create the token with `argocd account generate-token --account scry`.

## Home Assistant (`homeassistant`)

```toml
[[integrations.homeassistant]]
name = "home"
url = "https://ha.example.internal:8123"
token = "credman:scry/homeassistant"
domains = ["light", "switch", "climate", "script", "scene"]   # the common ones when empty
status_entities = ["binary_sensor.nas_online", "switch.rack_power"]
```

Finds the entities of the configured domains (by friendly name, entity ID, domain and area);
without `domains`: lights, switches, fans, covers, thermostats, media players, scenes, scripts,
automations, toggle helpers, locks and vacuums. Results show the state (brightness of lights,
current and target temperature of thermostats) and, with an administrator's token, the area.

Actions call Home Assistant's services for the entity:

| Domain | Actions | Risk |
|---|---|---|
| light | toggle (Enter), turn on, turn off, brighter / dimmer (±10 %) | change |
| switch, fan, input_boolean, media_player | toggle (Enter), turn on, turn off | change |
| script / scene | run / activate (Enter) | change |
| automation | trigger (Enter), enable, disable | change |
| climate | warmer / cooler by the entity's step (0.5 °C without one), within its limits | change |
| cover | close, stop | change |
| cover | **open** | dangerous |
| lock | lock | change |
| lock | **unlock** | dangerous |
| vacuum | start, return to dock | change |

A cover may be a garage door or a gate and a lock the front door, so opening and unlocking
always ask. A switch may cut the power of a machine; set `mode = "read-only"` or
`actions.confirm = "changes"` if that is a concern. Unavailable entities offer no actions. Every
result opens the entity in Home Assistant (the editor of an automation, script or scene, else
its history) and copies its entity ID.

The status has one check for the API (the number of entities), one per entry of
`status_entities` and one for updates:

| Entity | Down | Degraded | Ok |
|---|---|---|---|
| any | `unavailable` | | |
| `binary_sensor` (smoke, gas, moisture, CO, heat, safety) | `on` | | `off` |
| `binary_sensor` (problem, battery, tamper, update, cold) | | `on` | `off` |
| `binary_sensor` (door, garage door, window, opening: `on` is open; lock: `on` is unlocked) | | `on` | `off` |
| `binary_sensor` (connectivity, power, plug, running, presence) | `off` | | `on` |
| other `binary_sensor` (motion, occupancy, vibration, sound, no class, …) | | | `on` and `off` |
| `sensor`, `input_number`, `select`, … | | | any reading |
| `lock` / `vacuum` / `alarm_control_panel` | `jammed` / `error` / `triggered` | | otherwise |
| switches, automations and the rest | `error`, `problem` | `off` | otherwise |

The device class decides what `on` means: a closed door or a quiet motion sensor is fine; pick
the entity's class in Home Assistant (*Show as*) for the right mapping. `unknown` is unknown,
and an entity that does not exist is reported as unknown too. **Updates**:
`update.*` entities that are `on` (an update is available and not skipped) make one degraded
check naming them. Home Assistant lists **repairs** only through its WebSocket API, which Scry
does not use; they are not part of the status.

A poll asks Home Assistant once, without retries; the search keeps the last list (marked
*stale*) when a poll fails. A token Home Assistant rejects (HTTP 401) is not sent again on every
search: Scry returns the error at once for a minute, then for twice as long after each further
rejection (up to 30 minutes), or until the token in the Credential Manager changes. With
`ip_ban_enabled` Home Assistant would otherwise block the computer's address. Only a 401 on the
states, an entity or a service call counts as a rejected token, not the 401 of the area
template (see below). Areas that cannot be read for another reason are not asked again for five
minutes.

**Token.** Create a long-lived access token (your profile → Security → Long-lived access
tokens), best for a dedicated user. Every Home Assistant user may read and control every entity;
there are no finer rights. The area names come from a template (`POST /api/template`), which only
administrators may render. **A non-administrator's token loses the area names and nothing
else:** results have no area (no area line, no search by area name), while search, actions and
status work. Home Assistant refuses the template for such a token with 401 as well; Scry takes
that as "no areas", not as a rejected token, and does not send the template with that token
again until the token or the configuration changes (Home Assistant may log each refusal as a
failed login).

## OPNsense (`opnsense`)

```toml
[[integrations.opnsense]]
name = "fw"
url = "https://fw.example.internal"
api_key = "credman:scry/opnsense-key"
api_secret = "credman:scry/opnsense-secret"
tls = { fingerprint_sha256 = "…" }   # for the self-signed certificate
```

Finds interfaces (by description, identifier, device, address and MAC; OPNsense 23.1 or later),
gateways (by name, address and monitor IP, with latency and loss) and services (by description
and name). Enter opens the interface's settings, the gateways or the services page; interfaces
also copy their IPv4 address. A running service can be **restarted** (dangerous: it interrupts
the service, and for Unbound, DHCP, the firewall or the web interface the whole network, or
Scry's own access, depends on it), a stopped one **started** (change).

The status has one check per gateway (online is ok, packet loss or high latency degraded,
offline down; a gateway marked down on purpose is left out) and one for the firmware: the
result of the last firmware check, degraded while updates are available. Scry does not start a
firmware check itself, that would change the firewall's state; OPNsense runs one when the
dashboard or the firmware page is opened, or on a schedule (System → Settings → Cron). A poll
asks for the gateways and the firmware status only; interfaces and services are read for the
search. When the firmware status cannot be read once, the last firmware check stays and the gap
is a check of its own (`list/firmware`); the same holds for the gateways while the firmware
answers. In the search, a list that fails once (interfaces or services) keeps its last answer,
marked *stale*; only that list is marked. Services are read with `rowCount=-1`, so versions that
answer page by page return all of them. A rejected key (HTTP 401) is not sent again on every
search (see [rejected credentials](#status-overview)).

**Key.** Create a user for Scry (System → Access → Users) with the privileges for what it reads:
the interface overview, the gateways, the services and the firmware status (the API endpoints
`api/interfaces/overview/*`, `api/routes/gateway/*`, `api/core/service/*` and
`api/core/firmware/*`). Then add an API key in its row (the key icon); the downloaded file holds
key and secret. Without the firmware privilege the firmware check reports "no permission" and
everything else works; with `mode = "read-only"` no service is restarted.

## UniFi Network (`unifi`)

```toml
[[integrations.unifi]]
name = "net"
url = "https://unifi.example.internal"
api_key = "credman:scry/unifi"
site = "default"       # internal reference, name or ID of the site
```

Scry uses the official local Integration API of the Network application
(`/proxy/network/integration/v1`, as on UniFi OS consoles). The site is looked up by its
internal reference (`default` for the first site), name or ID. Finds the adopted devices (by
name, model, IP and MAC: access points, switches, gateways) and the connected clients (by name,
IP, MAC and the device they are connected to). Enter opens the devices or clients page of the
site; further actions copy the IP or MAC address. An online device can be **restarted**
(dangerous: everything behind a switch or access point drops off for a minute).

The status has one check per adopted device: online is ok; updating, getting ready, adopting or
isolated is degraded; offline or with an interrupted connection is down (an access point that
is gone shows as "access point · offline"). Devices pending adoption are left out. A poll asks
for the site and its devices only; the clients are read for the search (and cached like the
devices), so a large network is not read in full every minute, and a client list that cannot
be read leaves the devices and their checks alone.

**Key.** Create an API key in the Network application (Settings → Control Plane →
Integrations → Create API key). The key may read everything and restart devices; with
`mode = "read-only"` Scry offers no restart.

## Synology DSM (`synology`)

```toml
[[integrations.synology]]
name = "nas"
url = "https://nas.example.internal:5001"
username = "scry"
password = "credman:scry/nas"
```

Scry signs in to the DSM Web API (`/webapi/entry.cgi`, `SYNO.API.Auth`; `/webapi/auth.cgi` where
`entry.cgi` does not offer the sign-in, as on DSM 6) with the account and password and reuses the
session until DSM ends it, then signs in again. Every request is a
`POST` with a form body: neither the password nor the session ID is ever part of an address, and
both are removed from every error message. Finds shared folders (by name and location, with the
free space of their volume) and volumes (with file system and use). Shares open File Station at
the folder or DSM itself, or copy the network path (`\\nas.example.internal\photo`); volumes open
the Storage Manager. Nothing on the NAS is changed.

**A rejected password is not sent again on every search.** When DSM refuses the sign-in (wrong
password, disabled or blocked account, expired password, two-factor sign-in), Scry remembers it
and returns that error at once, without asking DSM, for a minute; every further refusal doubles
the wait, up to 30 minutes. A new password in the Credential Manager is tried at once, and a
successful sign-in ends the wait. DSM's *Auto Block* (Control Panel → Security → Account) would
otherwise block the computer's address after a few failed sign-ins, for the browser and the
shares as well. **Check connection** in the settings tries once, whatever the wait. Network
failures (no answer, HTTP 5xx) are no refusals and do not start a wait.

The status has one check per volume (crashed is down; degraded, repairing or from 90 % use
degraded) and one per drive (crashed or failing, also by S.M.A.R.T., is down; a warning is
degraded). When the shares or the storage cannot be read once (any DSM error other than a
missing right), that part keeps what it held last time (in the search marked *stale*) and is
reported as a check of its own (`list/shares`, `list/storage`); the other part stays current.

**Account.** Create a user for Scry (Control Panel → User & Group) without two-factor sign-in
(Scry cannot answer a code), allow it File Station (Applications) and give it read access to the
shares it may list. DSM shows volumes and drives only to members of the `administrators` group:
without it the shares are listed and the status reports "readable by administrators only". Use
HTTPS: the password is sent at every sign-in.

## HashiCorp Vault (`vault`)

```toml
[[integrations.vault]]
name = "main"
url = "https://vault.example.internal:8200"
```

The seal state of a Vault server, from `GET /v1/sys/health`, which needs no token. Vault names
its state by the status code (200 active, 429 standby, 472 disaster-recovery secondary, 473
performance standby, 501 not initialised, 503 sealed); Scry asks it to answer 200 in every state
(`standbyok`, `sealedcode`, … in the query) and reads the state from the answer, falling back to
the code. The server is one result, with its state and version, that opens the web interface
(`/ui/`) or copies its address. The status has one check: sealed is down, not initialised
degraded, active and every kind of standby ok. Search and status ask without retries; after a
failed poll the search shows the last state, marked *stale* (or "unreachable" when there is
none).

This is independent of `[vault]`, Scry's own secret store; list the same server here to see
when it is sealed.

## authentik (`authentik`)

```toml
[[integrations.authentik]]
name = "sso"
url = "https://auth.example.internal"
token = "credman:scry/authentik"
```

Finds the applications (by name, slug, group and publisher; with their launch address, group
and description) and the outposts (by name, type and the providers they serve). An application
opens its launch address (only an http(s) one; authentik marks applications without one as
`blank://blank`) or the application in the admin interface (`/if/admin/`), and copies the
address; an outpost opens the outpost list or copies its name. Nothing in authentik is changed.
The applications are asked for with `superuser_full_list=true`: an administrator's token sees
all of them, any other token those its user may open.

The status has one check per outpost that serves at least one provider, from the outpost's
health (`/api/v3/outposts/instances/<uuid>/health/`, one entry per running instance): no
instance connected is down, an instance with another version than the server (outdated) is
degraded, otherwise ok. Outposts without providers serve nothing and are left out; at most 25
outposts are asked per poll. Search results of outposts show what the last poll found. A list
that cannot be read (for example the outposts without permission) is a check of its own and
keeps what it held last time (marked *stale* in the search), so a confirmed outpost problem
does not vanish; the rest stays searchable. An outpost whose health cannot be read once keeps
its last health ("not readable now"). A token authentik rejects (401, or 403 "Token
invalid/expired") is not sent again on every search; a 403 "You do not have permission" only
leaves out that list.

**Token.** Create a user for Scry (Directory → Users; a service account works too) and give it,
through a role (Directory → Roles), the permissions to view applications and outposts
(`authentik_core.view_application`, `authentik_outposts.view_outpost`); then create a token for
it (Directory → Tokens and App passwords → Create, intent **API**). A token of an administrator
works as well, but may change everything.

## Uptime Kuma (`uptime_kuma`)

```toml
[[integrations.uptime_kuma]]
name = "kuma"
url = "https://status.example.internal"
status_pages = ["homelab", "public"]   # slugs: the last part of /status/<slug>
```

Scry reads the public status pages exactly as their web page does (`/api/status-page/<slug>`
for the monitors, `/api/status-page/heartbeat/<slug>` for the latest heartbeats and the
24-hour uptime). No account or API key is needed and none is used: only what the page shows
publicly is read. Finds the monitors of the pages (by name, group, type and tags; a monitor on
several pages once), with state, uptime and response time. Enter opens the status page; when
the page shows a monitor's address ("Show Clickable Link" in the page's settings; http(s) only),
it can be opened and copied too. Nothing is changed.

The status has one check per monitor, from its newest heartbeat:

| Heartbeat | Check |
|---|---|
| up | ok |
| maintenance (a planned maintenance window) | ok |
| pending (failed, retried before it counts as down) | degraded |
| down | down |
| none yet | unknown |

A page that cannot be read (wrong slug, not published) is an unknown check of its own, and its
monitors keep their last state (marked *stale* in the search) so their confirmed problems do
not vanish; only when no page answers is the instance unreachable. Uptime Kuma caches the
heartbeats of a page for about a minute, so the status is polled every 60 s.

**Page.** Create a status page (Status Pages → New Status Page) with the monitors that should
appear in Scry; Scry sees nothing that is not on one of the configured pages.

## Traefik (`traefik`)

```toml
[[integrations.traefik]]
name = "edge"
url = "https://traefik.example.internal"   # where the API and the dashboard are served
entry_points = ["websecure"]               # all when empty
username = "scry"                          # only if the API is behind basic authentication
password = "credman:scry/traefik"
```

Lists the HTTP routers (`/api/http/routers`, page by page) as a catalogue of services, by name,
host, service and provider. The web address of a router comes from its rule: every plain
`Host(…)` with a literal host name counts (Traefik v2 allows several), `https://` when the router
has TLS, else `http://`. Rules with only `HostRegexp`, wildcards or placeholders, and every rule
with a negation (`!Host(…)`, `!(Host(…) || …)`, `… && !PathPrefix(…)`), give no address; such
routers open the dashboard only. Enter opens the address; further
actions open the router in the dashboard (`/dashboard/#/http/routers/<name>`) and copy the
address and the rule. Traefik's own routers (`@internal`) are left out, and a plain HTTP router
for the same host as a TLS router (the usual redirect) is not listed twice. With
`entry_points` only routers of those entry points are listed (and only their services are
checked). TCP and UDP routers are not listed, and the port of an entry point is not added to
the address. Nothing in Traefik is changed.

**Routers and bookmarks.** The routers complement the bookmarks of `[[integrations.services]]`:
a router whose address has the host of a bookmark is not listed, so an application is found
once (as its bookmark, with its health check). Routers have no HTTP or TLS check of their own:
Traefik reports only whether it could set a router up and whether the servers behind it pass
their health checks. To check an application's reachability and certificate, add it as a
service.

The status has one check for the routers ("12 of 13 enabled"), one per router Traefik could not
set up (`warning`: degraded, `disabled`: down, with Traefik's error, e.g. a missing middleware)
and one per service whose health check fails (`/api/http/services`: some servers down is
degraded, all down is down). Services report server health only when a health check is
configured for them. Routers or services that cannot be read are a check of their own
(`list/routers`, `list/services`) and keep what they held last time (routers marked *stale* in
the search), so a confirmed problem does not vanish with one failed request. A password Traefik
rejects (HTTP 401; also without one configured) is not sent again on every search: CrowdSec or
fail2ban in front of Traefik would block the computer's address.

**Access.** The API must be enabled (`api: {}` in the static configuration) and reachable
through a router to `api@internal`, best over HTTPS with a `basicAuth` middleware (create the
entry with `htpasswd -nB scry`). `api.insecure: true` (port 8080 without any authentication)
works too, but only in a trusted network. The API only reads.

## Gitea and Forgejo (`gitea`)

```toml
[[integrations.gitea]]
name = "git"
url = "https://git.example.internal"
token = "credman:scry/gitea"
owners = ["homelab", "tobias"]   # users or organisations; all the token sees when empty
```

Finds the repositories (by name, owner, description, topics and language), with description,
language, stars and badges for private, archived, forks and mirrors. Without `owners` they are
those the token sees (`/api/v1/repos/search`); with them, each owner's (as a user, else as an
organisation). Enter opens the repository; further actions open its Actions, issues and pull
requests (where enabled) and copy the clone address over HTTPS or SSH and the name. Addresses
are taken from the server's answer only when they are http(s) (SSH clone addresses only when
they look like one), without user name and password. Nothing on the server is changed. At most
1000 repositories (20 pages of 50) per list.

The status checks the workflow runs of the ten most recently changed repositories that may have
some (not archived, no mirror, no fork, Actions not switched off): the newest 20 runs of each
(`/actions/runs` on Gitea 1.24+ and Forgejo, else `/actions/tasks` on Gitea 1.22 and 1.23). For
each workflow the newest run on the default branch that succeeded or failed counts (cancelled,
skipped and running ones are passed over); one failed workflow makes the repository's check
degraded ("ci failed (#42)", linked to the run where the server names it), otherwise it is ok.
A repository without any run is left alone for an hour. An owner that does not exist or cannot
be read is an unknown check of its own; its repositories from the last answer stay (marked
*stale* in the search) together with their checks. A repository whose runs cannot be read keeps
its last check ("not readable now") and is unknown only when there is none or it is older than
the [time an old answer is kept](#status-overview); a token that may not read the runs (403) is
one check "Actions". A token the server rejects (401) is not sent again on every search, and no
further owner or repository is asked with it. Search results show what the last poll found
("workflow failed").

**Token.** Create an access token (Settings → Applications → Generate New Token) with the scope
**repository: Read** (older versions without scopes: any token of the user). The token sees
what its user sees; a dedicated user with read access to the relevant organisations is the
safest choice.

## GitHub (`github`)

```toml
[[integrations.github]]
name = "github"
token = "credman:scry/github"
owners = ["example-org"]   # all the token may access when empty
# url = "https://ghe.example.internal/api/v3"   # GitHub Enterprise Server only
```

The keyword is **`ghub`**: `gh` is the built-in GitHub web search (`[web]`). To use `gh` here,
set `keyword = "gh"` on the entry and rename or remove that engine (otherwise both answer).
Finds the repositories like Gitea above. Without `owners` they are all the token may access
(`/user/repos`: own, collaborations, organisations); with them, each organisation's
(`/orgs/<owner>/repos`, private ones included when the token may read them), the token's own
account (`/user/repos?affiliation=owner`, with its private repositories) or another user's
public ones (`/users/<owner>/repos`). At most 1000 per list (10 pages of 100).

The status checks the runs on the default branch of the ten most recently pushed repositories
(not archived, no fork), the newest 20 each, one request after the other, judged as with Gitea.
Requests are conditional (`If-None-Match` with the answer's `ETag`): an unchanged answer does
not count against the rate limit, and the default poll interval is 5 minutes. When the rate
limit is used up (`x-ratelimit-remaining: 0`, a 403 or 429 that says so, or a 403 whose message
names a rate limit, as GitHub's secondary limit may come without headers), Scry sends no
request until it is renewed (`x-ratelimit-reset`, `Retry-After`, else one minute): the search
shows the last list (marked *stale*), the status keeps the last checks and adds a degraded
check "rate limit" that says when requests resume. The answers kept for conditional requests
are bounded (128, 4 MiB in all). Owners and runs that cannot be read once are handled as with
Gitea. A token GitHub rejects (401 "Bad credentials", for example an expired fine-grained token,
or 403 "Maximum number of login attempts exceeded") is not sent again on every search: after a
series of failed sign-ins GitHub refuses even valid ones for a while.

**Token.** Left empty, the field reads the standard entry, the Latinum token in Vault that the
updates read as well (`apps/extern/github/latinum-releases-read#TOKEN`, Contents: Read on the
Latinum repositories). Without `owners` Scry then lists the repositories that token reaches; for
the status give it **Actions: Read** as well. For other repositories, create a token of your own:
a fine-grained personal access token (Settings → Developer settings →
Personal access tokens → Fine-grained tokens) for the owner (your account or an organisation),
with access to the repositories Scry should list and the repository permissions **Metadata:
Read** and **Actions: Read**; nothing else is needed. A classic token needs `repo` for private
repositories (`public_repo` for public ones only). Without **Actions: Read** the status reports
one check "Actions" instead of the runs. For GitHub Enterprise Server set `url` to its API
address (`https://<host>/api/v3`).

## Twitch (`twitch`)

```toml
[[integrations.twitch]]
name = "me"
# client_id = "abcdefghijklmnopqrstuvwxyz0123"   # unset: standard entry apps/windows/scry/oauth/CLIENT_ID
# streamlink = 'C:\Program Files\Streamlink\bin\streamlink.exe'   # found by itself when unset
# cavea = 'C:\Program Files\Cavea\Cavea.exe'                         # found by itself when unset
# open_with = "cavea"        # what Enter opens: "browser" (default), "streamlink" or "cavea"
# click = "cavea"            # a click; unset: the same as Enter
# middle_click = "browser"   # a middle click; unset: nothing
# ctrl_enter = "streamlink"  # unset: the second action of the list
# shift_enter = "browser"    # unset: the third action of the list
# chat = "chatterino"        # opened with the channel: "none" (default), "browser", "chatterino"
```

The keyword is **`tw`**: it lists the channels you follow that are live now, most viewers first
(up to 500), with category, title, viewers and profile picture; typing a channel, a game or a
tag narrows the list, and the channels are also found without the keyword. **Enter** opens the
channel in the browser. Further actions open its chat in a window of its own, copy its address,
and, when the programs are installed, **open it in Streamlink** (the stream plays in Streamlink's
player, without a browser) or **open it in Cavea**. The list is kept for 30 seconds. Twitch is no status source: it
adds nothing to the status line.

**What Enter does** is set in the Twitch card of the settings: *Enter opens* the channel in the
browser (default), in Streamlink or in Cavea (the browser while the program is not found), and
*Open the chat too* opens a chat with it: none (default), Twitch's chat window in the browser, or
**Chatterino** (not with Cavea, which shows the chat itself).

**Each other way to open** has a setting of its own with the same players: *Ctrl+Enter opens*,
*Shift+Enter opens*, *A click opens* and *A middle click opens*. Unset, Ctrl/Shift+Enter run the
second/third action of the list, a click does what Enter does and a middle click nothing. A way
set to the same player as Enter runs Enter's action, chat included; another player opens only
the channel there (*Open in browser*, *Open in Streamlink*, *Open in Cavea*). The result carries
these as gestures (`Item.gestures`, action ids); the action menu (Tab) shows Ctrl+↵ and Shift+↵
next to the actions they run. Chatterino takes no channel from outside while it runs, and starting it again
would start a second Chatterino; so when it runs, Scry brings its window to the front (or, when
it sits in the notification area, leaves it there) and puts the channel name on the clipboard,
and the launcher says so; when it does not run, Scry starts it with `--activate t:<channel>`,
which opens the channel as a tab. `chatterino.exe` is found on PATH, in
`%LOCALAPPDATA%\Programs\Chatterino` or `%ProgramFiles%\Chatterino`, or set in `chatterino`
(shown only when Chatterino is the chat). With either choice, Enter runs in the provider; the
channel page alone stays in the action menu (*Open in browser*), and *Open chat* opens the chat
of the chosen kind. A channel in the launcher's *recently used* list gets these actions as the
entry sets them now (without the viewer count of then); started from there, Twitch is asked
whether it is live now, and one that is offline says so (Enter on it again within half a minute
does not ask again).

**Setting up.**

1. On [dev.twitch.tv/console](https://dev.twitch.tv/console) register an application: any name,
   OAuth redirect URL `http://localhost` (required by the form, not used), category "Application
   Integration", client type **Public**. Copy its **Client ID**; a client secret is not needed.
2. In Scry's settings, *Integrations → Add an integration → Twitch*: enter the Client ID and
   save. Or leave it empty: Scry then reads the standard entry
   `apps/windows/scry/oauth/CLIENT_ID`, which Castellan fills from Vault
   (`apps/windows/scry/oauth#CLIENT_ID`). The value is read for every request, so a new one
   counts without a restart; a value that is no Client ID is never sent, and the error names
   the entry it came from.
3. Click **Sign in to Twitch**. Scry opens twitch.tv/activate with the code filled in and shows
   the code; confirm it there. The card then says "Signed in as …".

Scry asks only for the permission `user:read:follows` (read the followed channels). The token
and its refresh token are kept in the Windows Credential Manager under `scry/twitch/<name>`,
never in `scry.toml`; Scry renews the token by itself (every renewal stores the new pair, as
Twitch accepts a refresh token once; the search, the connection check, signing in and signing
out never overlap for one entry). As Twitch asks of every app, Scry has the token confirmed
(`validate`) before the first list and then hourly. If Twitch no longer accepts the refresh token
(Scry not used for 30 days, or access removed on twitch.tv), the entry is deleted at once: the
search says the sign-in has expired, the card offers *Sign in to Twitch* again, and the token is
not sent again. The sign-in remembers the Client ID it was made with: when the current one
differs (another value in the entry or in Vault), Scry does not renew, so the sign-in is not used
up; the search asks to sign in again or to restore the earlier Client ID. **Sign out** revokes the tokens at Twitch and deletes the entry; from the next fetch
(within 30 seconds) the search shows no list of that account any more. Renaming or removing a Twitch entry leaves its
`scry/twitch/<name>` behind; it can be deleted on the *Credentials* page. `tls`,
`poll_interval` and `mode` are ignored with a warning: Twitch's addresses are public, nothing is
polled and nothing changed.

**Streamlink.** Without `streamlink`, Scry looks for `streamlink.exe` on PATH and in
`%ProgramFiles%\Streamlink\bin` and `%LOCALAPPDATA%\Programs\Streamlink\bin`; the settings
show what it found. A `streamlink` that does not exist is looked for the same way, and the card
says so. The player and its options come from Streamlink's own configuration (VLC
by default). Scry starts Streamlink without a console window with two arguments, the channel's
address and the quality `best`, and watches it for five seconds: if it ends in that time (no
player, stream offline), the launcher shows the end of its output. Results of remote systems may
not start programs; this action is the one exception, and it is narrow: the provider runs it
itself, the program is the one configured or found on this PC, and the channel must be in the
current list with a name of the characters Twitch allows (`a-z`, `0-9`, `_`).

**Cavea.** Without `cavea`, Scry looks for `Cavea.exe` on PATH, then in `%ProgramFiles%\Cavea`
(where its installer puts it) and `%LOCALAPPDATA%\Programs\Cavea`; the settings show what it
found. Like Streamlink, it is looked for when the integrations are set up: after installing it,
reload Scry. When Enter or another way is set to Cavea and it is not found, the browser opens.
Scry starts it without a console window as `Cavea.exe --kanal <channel>` and does not wait for
it: a running Cavea takes the channel over (the new start hands it on and ends), otherwise
Cavea starts and opens it once signed in. The same narrow exception as for Streamlink applies:
the provider starts the program itself, and only for a channel of the current list.
