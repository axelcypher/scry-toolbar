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

Results of these systems come from other machines: they can only open web addresses (no
programs, no local files, no file icons), and actions that change something follow
[`actions.confirm`](configuration.md#actions) (dangerous ones always ask) and are written to the
audit log before they run.

## Status overview

The status of every system is polled in the background, each on its own interval
(`poll_interval`, at least 10 s), and again when the launcher opens. A poll asks the system
once, without retries, and always fetches anew. A change to worse counts only when two polls in
a row see it, so a single slow answer is no outage; that holds as well for a check that only
appears with a problem (a restarting container, a pod in `CrashLoopBackOff`, an overdue backup
group) once the system has answered before. A recovery counts at once. The launcher shows a
status line under the search box (`appearance.status_line`): everything fine, or the number of
problems with the worst one; a click lists the problems (`!`). `!` alone lists what needs
attention (problems, and checks or systems whose state is unknown), `! *` every check with the
problems first, `! text` searches every check. The tray tooltip names the number of problems.
When one part of a system fails to answer once, what it held last time stays in place (marked as
not readable), so its confirmed problems do not vanish with a single failed request.

When one part of a system cannot be read (a datastore that is not mounted, a Kubernetes
namespace the account may not see, one of Komodo's lists), that part is reported as a check of
its own and everything else stays searchable and checked; only when nothing answers is the whole
system unreachable.

The search keeps the last answer of a system for up to ten times its cache time while the
system does not answer, also after a failed status poll; such results carry the badge *stale*.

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
24 hours. The backup groups are read per datastore: one that cannot be read (a removable
datastore that is not mounted, maintenance mode, no rights on it) is down with the server's
reason, and the other datastores and their groups stay as they are.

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
