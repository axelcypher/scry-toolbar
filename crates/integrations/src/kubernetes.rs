//! Kubernetes: nodes, workloads, ingresses and pods with problems of a cluster (k3s, …).
//!
//! Six lists (nodes, deployments, statefulsets, daemonsets, pods, ingresses) are asked in
//! parallel and cached together, so typing does not ask the API server on every key. With
//! `namespaces` set, the namespaced lists are asked per namespace (`…/namespaces/<ns>/…`); nodes
//! are always the cluster's. Ingresses open their hosts; workloads and pods copy their name or a
//! `kubectl logs` command. With the keyword, the namespaces of these lists are results as well
//! (what is in them, pods with problems) and lead to their objects (`k8s <namespace> `). Actions patch a workload (rollout restart, scale) or delete a pod for
//! its controller to replace; they are refused in read-only mode, and the account needs no more
//! than `get`/`list` without them. Status: node readiness, workloads with fewer ready replicas
//! than wanted, and pods with problems. A list that cannot be read (a namespace the account may
//! not see, a resource it lacks rights for) is left out and reported as a check of its
//! namespace; the other lists stay usable. Finished pods (`Succeeded`) are not asked for: they
//! are never a problem, and completed jobs would otherwise fill the list.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, SecondsFormat, Utc};
use scry_config::integrations::KubernetesConfig;
use scry_config::{CommonFields, Integration};
use scry_core::{
    Action, ActionKind, ActionOutcome, Badge, Icon, Item, Preview, Provider, ProviderError,
    ProviderInfo, Query, Risk, Tone,
};
use scry_net::{ErrorKind, Http, Method, NetError, RequestBuilder, header};
use scry_secrets::SecretString;
use scry_status::{Check, Health, StatusSource};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;

use crate::common::{self, AnsweredParts, Cache, Credential, Ctx, Kind, SignInGuard};

pub const KIND: Kind = Kind {
    key: "kubernetes",
    label: "Kubernetes",
    keyword: "k8s",
    icon: "cloud",
    timeout: Duration::from_secs(10),
    poll: Duration::from_secs(30),
    inventory_ttl: Duration::from_secs(15),
    actions: true,
};

/// A pod still pending after this long has a problem (scheduling, volumes, image pulls).
pub const PENDING_GRACE: Duration = Duration::from_secs(5 * 60);
/// A pod with more restarts than this has a problem …
pub const MAX_RESTARTS: u32 = 5;
/// … if a container terminated within this window: an old count of a pod that runs stably since
/// is no problem.
pub const RESTART_WINDOW: Duration = Duration::from_secs(3600);
/// Waiting reasons of a container that does not come up by itself.
const BAD_WAITING: &[&str] = &[
    "CrashLoopBackOff",
    "ImagePullBackOff",
    "ErrImagePull",
    "CreateContainerConfigError",
    "CreateContainerError",
    "InvalidImageName",
    "RunContainerError",
];

const CORE: &str = "api/v1";
const APPS: &str = "apis/apps/v1";
const NETWORKING: &str = "apis/networking.k8s.io/v1";

/// Pods that can have a problem: finished ones (`Succeeded`) are left out by the API server.
const POD_SELECTOR: (&str, &str) = ("fieldSelector", "status.phase!=Succeeded");

const RESTART: &str = "rollout.restart";
const SCALE_UP: &str = "scale.up";
const SCALE_DOWN: &str = "scale.down";
const DELETE_POD: &str = "pod.delete";
const COMMANDS: &[&str] = &[RESTART, SCALE_UP, SCALE_DOWN, DELETE_POD];

/// The time source: the restart annotation and the age of pending pods depend on it.
pub type Clock = fn() -> DateTime<Utc>;

// --- The API's shapes (only the fields Scry reads; everything is optional) ---

#[derive(Debug, Deserialize)]
struct List<T> {
    /// `null` for an empty list in some API servers.
    items: Option<Vec<T>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Meta {
    name: String,
    namespace: Option<String>,
    labels: Option<BTreeMap<String, String>>,
    owner_references: Option<Vec<OwnerRef>>,
    creation_timestamp: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct OwnerRef {
    kind: String,
    name: String,
    controller: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawNode {
    metadata: Meta,
    spec: Option<NodeSpec>,
    status: Option<NodeStatus>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct NodeSpec {
    unschedulable: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct NodeStatus {
    conditions: Option<Vec<Condition>>,
    node_info: Option<NodeInfo>,
    addresses: Option<Vec<Address>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Condition {
    #[serde(rename = "type")]
    kind: String,
    status: String,
    reason: Option<String>,
    message: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct NodeInfo {
    kubelet_version: Option<String>,
    os_image: Option<String>,
    architecture: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Address {
    #[serde(rename = "type")]
    kind: String,
    address: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawWorkload {
    metadata: Meta,
    spec: Option<WorkloadSpec>,
    status: Option<WorkloadStatus>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct WorkloadSpec {
    replicas: Option<u32>,
    template: Option<Template>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Template {
    spec: Option<TemplateSpec>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TemplateSpec {
    containers: Option<Vec<ContainerSpec>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ContainerSpec {
    image: Option<String>,
}

/// Deployments and StatefulSets use the `*Replicas` fields, DaemonSets the `*NumberScheduled`
/// and `number*` ones.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct WorkloadStatus {
    replicas: Option<u32>,
    ready_replicas: Option<u32>,
    available_replicas: Option<u32>,
    updated_replicas: Option<u32>,
    current_number_scheduled: Option<u32>,
    desired_number_scheduled: Option<u32>,
    number_ready: Option<u32>,
    number_available: Option<u32>,
    updated_number_scheduled: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawPod {
    metadata: Meta,
    spec: Option<PodSpec>,
    status: Option<PodStatus>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PodSpec {
    node_name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct PodStatus {
    phase: Option<String>,
    reason: Option<String>,
    message: Option<String>,
    container_statuses: Option<Vec<ContainerStatus>>,
    init_container_statuses: Option<Vec<ContainerStatus>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ContainerStatus {
    restart_count: Option<u32>,
    state: Option<ContainerState>,
    last_state: Option<ContainerState>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ContainerState {
    waiting: Option<Waiting>,
    terminated: Option<Terminated>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Waiting {
    reason: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Terminated {
    finished_at: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RawIngress {
    metadata: Meta,
    spec: Option<IngressSpec>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct IngressSpec {
    ingress_class_name: Option<String>,
    rules: Option<Vec<Rule>>,
    tls: Option<Vec<IngressTls>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Rule {
    host: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct IngressTls {
    hosts: Option<Vec<String>>,
}

fn time(s: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s?)
        .ok()
        .map(|t| t.with_timezone(&Utc))
}

/// How long ago `t` was (`None` for a time in the future).
fn age(now: DateTime<Utc>, t: DateTime<Utc>) -> Option<Duration> {
    now.signed_duration_since(t).to_std().ok()
}

// --- What Scry keeps of it ---

/// A node of the cluster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    /// The `Ready` condition: `True`, `False` or `Unknown` (also when it is missing).
    pub ready: String,
    /// Why the node is not ready (reason and message of the condition).
    pub reason: Option<String>,
    /// From the `node-role.kubernetes.io/<role>` labels.
    pub roles: Vec<String>,
    pub kubelet_version: Option<String>,
    pub os_image: Option<String>,
    pub architecture: Option<String>,
    pub internal_ip: Option<String>,
    /// Cordoned: no new pods are scheduled on it.
    pub unschedulable: bool,
}

impl Node {
    fn from_raw(r: RawNode) -> Option<Self> {
        if r.metadata.name.is_empty() {
            return None;
        }
        let status = r.status.unwrap_or_default();
        let ready = status
            .conditions
            .unwrap_or_default()
            .into_iter()
            .find(|c| c.kind == "Ready");
        let reason = ready.as_ref().and_then(|c| {
            let parts: Vec<&str> = [c.reason.as_deref(), c.message.as_deref()]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .collect();
            (!parts.is_empty()).then(|| parts.join(": "))
        });
        let info = status.node_info.unwrap_or_default();
        let roles = r
            .metadata
            .labels
            .unwrap_or_default()
            .into_keys()
            .filter_map(|k| {
                k.strip_prefix("node-role.kubernetes.io/")
                    .filter(|role| !role.is_empty())
                    .map(str::to_owned)
            })
            .collect();
        Some(Self {
            name: r.metadata.name,
            ready: ready.map_or_else(|| "Unknown".to_owned(), |c| c.status),
            reason,
            roles,
            kubelet_version: info.kubelet_version,
            os_image: info.os_image,
            architecture: info.architecture,
            internal_ip: status
                .addresses
                .unwrap_or_default()
                .into_iter()
                .find(|a| a.kind == "InternalIP")
                .map(|a| a.address),
            unschedulable: r.spec.and_then(|s| s.unschedulable).unwrap_or(false),
        })
    }

    pub fn id(&self) -> String {
        format!("node/{}", self.name)
    }

    pub fn is_ready(&self) -> bool {
        self.ready == "True"
    }
}

/// The kind of a workload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkloadKind {
    Deployment,
    StatefulSet,
    DaemonSet,
}

impl WorkloadKind {
    /// Key in item ids and action arguments (`deployment`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Deployment => "deployment",
            Self::StatefulSet => "statefulset",
            Self::DaemonSet => "daemonset",
        }
    }

    /// The resource in API paths (`deployments`).
    fn resource(self) -> &'static str {
        match self {
            Self::Deployment => resource::DEPLOYMENTS,
            Self::StatefulSet => resource::STATEFULSETS,
            Self::DaemonSet => resource::DAEMONSETS,
        }
    }

    /// The name Kubernetes uses (`Deployment`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Deployment => "Deployment",
            Self::StatefulSet => "StatefulSet",
            Self::DaemonSet => "DaemonSet",
        }
    }

    /// DaemonSets run one pod per node; they have no replica count to change.
    pub fn scalable(self) -> bool {
        !matches!(self, Self::DaemonSet)
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Deployment => "box",
            Self::StatefulSet => "database",
            Self::DaemonSet => "network",
        }
    }
}

/// A Deployment, StatefulSet or DaemonSet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workload {
    pub kind: WorkloadKind,
    pub name: String,
    pub namespace: String,
    /// Wanted pods: `spec.replicas` (1 when unset) or `desiredNumberScheduled`.
    pub desired: u32,
    /// Pods that exist (`status.replicas`, `currentNumberScheduled`).
    pub current: u32,
    pub ready: u32,
    pub available: u32,
    pub updated: u32,
    /// Images of the pod template's containers.
    pub images: Vec<String>,
}

impl Workload {
    fn from_raw(kind: WorkloadKind, r: RawWorkload) -> Option<Self> {
        if r.metadata.name.is_empty() {
            return None;
        }
        let spec = r.spec.unwrap_or_default();
        let s = r.status.unwrap_or_default();
        let images = spec
            .template
            .and_then(|t| t.spec)
            .and_then(|s| s.containers)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|c| c.image)
            .collect();
        let (desired, current, ready, available, updated) = match kind {
            WorkloadKind::DaemonSet => (
                s.desired_number_scheduled.unwrap_or(0),
                s.current_number_scheduled.unwrap_or(0),
                s.number_ready.unwrap_or(0),
                s.number_available.unwrap_or(0),
                s.updated_number_scheduled.unwrap_or(0),
            ),
            _ => (
                spec.replicas.unwrap_or(1),
                s.replicas.unwrap_or(0),
                s.ready_replicas.unwrap_or(0),
                s.available_replicas.unwrap_or(0),
                s.updated_replicas.unwrap_or(0),
            ),
        };
        Some(Self {
            kind,
            name: r.metadata.name,
            namespace: r.metadata.namespace.unwrap_or_default(),
            desired,
            current,
            ready,
            available,
            updated,
            images,
        })
    }

    pub fn id(&self) -> String {
        format!("{}/{}/{}", self.kind.key(), self.namespace, self.name)
    }

    /// Ok when every wanted pod is ready, down when none is.
    pub fn health(&self) -> Health {
        if self.ready >= self.desired {
            Health::Ok
        } else if self.ready == 0 {
            Health::Down
        } else {
            Health::Degraded
        }
    }
}

/// The workload that controls a pod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    /// `ReplicaSet`, `StatefulSet`, `Job`, … (a ReplicaSet of a known Deployment is shown as
    /// that `Deployment`).
    pub kind: String,
    pub name: String,
}

/// A pod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pod {
    pub name: String,
    pub namespace: String,
    /// `Pending`, `Running`, `Succeeded`, `Failed` or `Unknown`.
    pub phase: String,
    /// Why the pod is in its phase (`Evicted`, …).
    pub reason: Option<String>,
    pub message: Option<String>,
    pub node: Option<String>,
    /// Its controller; without one, nothing replaces a deleted pod.
    pub controller: Option<Owner>,
    /// Restarts of its containers together.
    pub restarts: u32,
    /// The first reason a container (init containers included) waits for.
    pub waiting: Option<String>,
    pub created: Option<DateTime<Utc>>,
    /// When a container terminated last.
    pub last_termination: Option<DateTime<Utc>>,
}

/// Why a pod needs attention.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PodProblem {
    /// A container waits for a reason it does not recover from by itself (`CrashLoopBackOff`).
    Waiting(String),
    /// The pod failed, with the reason if known (`Evicted`).
    Failed(Option<String>),
    /// Pending for longer than [`PENDING_GRACE`].
    Pending(Duration),
    /// More than [`MAX_RESTARTS`] restarts, the last within [`RESTART_WINDOW`].
    Restarts(u32),
}

impl PodProblem {
    fn text(&self, ctx: &Ctx) -> String {
        match self {
            Self::Waiting(reason) => reason.clone(),
            Self::Failed(Some(reason)) => {
                format!("{} ({reason})", ctx.tr("Fehlgeschlagen", "Failed"))
            }
            Self::Failed(None) => ctx.tr("Fehlgeschlagen", "Failed").to_owned(),
            Self::Pending(age) => {
                let span = span(*age);
                if ctx.german {
                    format!("seit {span} ausstehend")
                } else {
                    format!("pending for {span}")
                }
            }
            Self::Restarts(n) => format!("{n} {}", ctx.tr("Neustarts", "restarts")),
        }
    }

    fn tone(&self) -> Tone {
        match self {
            Self::Waiting(_) | Self::Failed(_) => Tone::Error,
            Self::Pending(_) | Self::Restarts(_) => Tone::Warning,
        }
    }
}

/// A duration in minutes, or hours from two hours on.
fn span(d: Duration) -> String {
    let min = d.as_secs() / 60;
    if min < 120 {
        format!("{min} min")
    } else {
        format!("{} h", min / 60)
    }
}

impl Pod {
    fn from_raw(r: RawPod) -> Option<Self> {
        if r.metadata.name.is_empty() {
            return None;
        }
        let status = r.status.unwrap_or_default();
        let containers = status.container_statuses.unwrap_or_default();
        let init = status.init_container_statuses.unwrap_or_default();
        let waiting = init
            .iter()
            .chain(&containers)
            .filter_map(|c| c.state.as_ref()?.waiting.as_ref()?.reason.clone())
            .find(|r| BAD_WAITING.contains(&r.as_str()))
            .or_else(|| {
                init.iter()
                    .chain(&containers)
                    .find_map(|c| c.state.as_ref()?.waiting.as_ref()?.reason.clone())
            });
        let last_termination = containers
            .iter()
            .filter_map(|c| {
                time(
                    c.last_state
                        .as_ref()?
                        .terminated
                        .as_ref()?
                        .finished_at
                        .as_deref(),
                )
            })
            .max();
        let controller = r
            .metadata
            .owner_references
            .unwrap_or_default()
            .into_iter()
            .find(|o| o.controller == Some(true) && !o.name.is_empty())
            .map(|o| Owner {
                kind: o.kind,
                name: o.name,
            });
        Some(Self {
            name: r.metadata.name,
            namespace: r.metadata.namespace.unwrap_or_default(),
            phase: status.phase.unwrap_or_else(|| "Unknown".to_owned()),
            reason: status.reason,
            message: status.message,
            node: r.spec.and_then(|s| s.node_name),
            controller,
            restarts: containers
                .iter()
                .map(|c| c.restart_count.unwrap_or(0))
                .fold(0u32, u32::saturating_add),
            waiting,
            created: time(r.metadata.creation_timestamp.as_deref()),
            last_termination,
        })
    }

    pub fn id(&self) -> String {
        format!("pod/{}/{}", self.namespace, self.name)
    }

    /// The pod's problem at `now`, if it has one. A finished pod (`Succeeded`) has none.
    pub fn problem(&self, now: DateTime<Utc>) -> Option<PodProblem> {
        if self.phase == "Succeeded" {
            return None;
        }
        if let Some(w) = self
            .waiting
            .as_ref()
            .filter(|w| BAD_WAITING.contains(&w.as_str()))
        {
            return Some(PodProblem::Waiting(w.clone()));
        }
        if self.phase == "Failed" {
            return Some(PodProblem::Failed(self.reason.clone()));
        }
        if self.phase == "Pending"
            && let Some(a) = self.created.and_then(|c| age(now, c))
            && a >= PENDING_GRACE
        {
            return Some(PodProblem::Pending(a));
        }
        let recent = self
            .last_termination
            .is_none_or(|t| age(now, t).is_none_or(|a| a <= RESTART_WINDOW));
        if self.restarts > MAX_RESTARTS && recent {
            return Some(PodProblem::Restarts(self.restarts));
        }
        None
    }
}

/// A host of an ingress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngressHost {
    pub host: String,
    /// Listed in the ingress's `tls` section (or covered by a `tls` entry without hosts).
    pub tls: bool,
}

impl IngressHost {
    /// The address to open: `https://` with TLS, else `http://`. `None` for wildcard hosts.
    pub fn url(&self) -> Option<String> {
        if self.host.contains('*') {
            return None;
        }
        let scheme = if self.tls { "https" } else { "http" };
        Url::parse(&format!("{scheme}://{}/", self.host))
            .ok()
            .filter(|u| u.host_str().is_some())
            .map(String::from)
    }
}

/// An ingress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ingress {
    pub name: String,
    pub namespace: String,
    pub class: Option<String>,
    /// Hosts of its rules, each once, in order.
    pub hosts: Vec<IngressHost>,
}

impl Ingress {
    fn from_raw(r: RawIngress) -> Option<Self> {
        if r.metadata.name.is_empty() {
            return None;
        }
        let spec = r.spec.unwrap_or_default();
        let tls = spec.tls.unwrap_or_default();
        // A `tls` entry without hosts covers every host of the ingress.
        let tls_all = tls
            .iter()
            .any(|t| t.hosts.as_ref().is_none_or(Vec::is_empty));
        let tls_hosts: Vec<String> = tls
            .into_iter()
            .flat_map(|t| t.hosts.unwrap_or_default())
            .collect();
        let mut hosts: Vec<IngressHost> = Vec::new();
        for host in spec
            .rules
            .unwrap_or_default()
            .into_iter()
            .filter_map(|r| r.host)
        {
            if host.is_empty() || hosts.iter().any(|h| h.host == host) {
                continue;
            }
            let tls = tls_all || tls_hosts.contains(&host);
            hosts.push(IngressHost { host, tls });
        }
        Some(Self {
            name: r.metadata.name,
            namespace: r.metadata.namespace.unwrap_or_default(),
            class: spec.ingress_class_name,
            hosts,
        })
    }

    pub fn id(&self) -> String {
        format!("ingress/{}/{}", self.namespace, self.name)
    }
}

/// A list the API server did not give.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap {
    /// The namespace it was asked in; `None` for a list of the whole cluster.
    pub namespace: Option<String>,
    /// `pods`, `deployments`, …
    pub resource: &'static str,
    pub error: String,
}

/// Everything Scry knows of the cluster.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inventory {
    pub nodes: Vec<Node>,
    pub workloads: Vec<Workload>,
    pub pods: Vec<Pod>,
    pub ingresses: Vec<Ingress>,
    /// Lists that failed while others answered.
    pub gaps: Vec<Gap>,
    /// When each list last answered ([`part_key`]), and which ones are taken over.
    pub parts: AnsweredParts,
}

/// The resources Scry lists, as in the API paths; with a namespace each is a part of
/// [`Inventory::parts`] ([`part_key`]).
mod resource {
    pub const NODES: &str = "nodes";
    pub const DEPLOYMENTS: &str = "deployments";
    pub const STATEFULSETS: &str = "statefulsets";
    pub const DAEMONSETS: &str = "daemonsets";
    pub const PODS: &str = "pods";
    pub const INGRESSES: &str = "ingresses";
}

/// The key of a list in [`Inventory::parts`]: `pods@apps`, `nodes@*` for the whole cluster.
fn part_key(resource: &str, namespace: Option<&str>) -> String {
    format!("{resource}@{}", namespace.unwrap_or("*"))
}

impl Inventory {
    /// Takes what the lists that did not answer held last time from `previous`: a list that
    /// fails once does not make its objects (and their confirmed problems) vanish. A list is
    /// taken over only while its last real answer is younger than `limit` (carrying it again
    /// does not make it younger); its objects are stale in the search. The gaps stay, so the
    /// status still says that this part is not current.
    fn carry_over(&mut self, previous: &Inventory, limit: Duration) {
        for g in &self.gaps {
            if !self.parts.carry(
                &previous.parts,
                &part_key(g.resource, g.namespace.as_deref()),
                limit,
            ) {
                continue;
            }
            let here = |namespace: &str| g.namespace.as_deref().is_none_or(|n| n == namespace);
            match g.resource {
                resource::NODES => self.nodes = previous.nodes.clone(),
                resource::PODS => self
                    .pods
                    .extend(previous.pods.iter().filter(|p| here(&p.namespace)).cloned()),
                resource::INGRESSES => self.ingresses.extend(
                    previous
                        .ingresses
                        .iter()
                        .filter(|i| here(&i.namespace))
                        .cloned(),
                ),
                resource => self.workloads.extend(
                    previous
                        .workloads
                        .iter()
                        .filter(|w| w.kind.resource() == resource && here(&w.namespace))
                        .cloned(),
                ),
            }
        }
    }

    /// Whether the objects of `resource` in `namespace` come from a list taken over from an
    /// earlier answer.
    fn carried(&self, resource: &str, namespace: &str) -> bool {
        self.parts.is_carried(&part_key(resource, None))
            || self.parts.is_carried(&part_key(resource, Some(namespace)))
    }
}

/// The answers of one list, each with the namespace it was asked in (`None`: the cluster).
type Answers<T> = Vec<(Option<String>, Result<Vec<T>, NetError>)>;

/// The answers of one fetch: how many lists answered, which did not, and the first error.
#[derive(Default)]
struct Parts {
    answered: usize,
    gaps: Vec<Gap>,
    first_error: Option<NetError>,
    times: AnsweredParts,
}

impl Parts {
    /// The items of the lists that answered; the others become gaps.
    fn take<T>(&mut self, resource: &'static str, results: Answers<T>) -> Vec<T> {
        let mut out = Vec::new();
        for (namespace, result) in results {
            match result {
                Ok(list) => {
                    self.answered += 1;
                    self.times
                        .answered(part_key(resource, namespace.as_deref()));
                    out.extend(list);
                }
                Err(e) => {
                    self.gaps.push(Gap {
                        namespace,
                        resource,
                        error: e.to_string(),
                    });
                    self.first_error.get_or_insert(e);
                }
            }
        }
        out
    }
}

/// Shows the ReplicaSet of a pod as its Deployment (`web-5d4f8c7b9` → `web`).
fn resolve_owners(pods: &mut [Pod], workloads: &[Workload]) {
    for p in pods {
        let Some(owner) = p.controller.as_mut().filter(|o| o.kind == "ReplicaSet") else {
            continue;
        };
        let deployment = workloads.iter().find(|w| {
            w.kind == WorkloadKind::Deployment
                && w.namespace == p.namespace
                && owner
                    .name
                    .strip_prefix(w.name.as_str())
                    .and_then(|rest| rest.strip_prefix('-'))
                    .is_some_and(|hash| !hash.is_empty() && !hash.contains('-'))
        });
        if let Some(d) = deployment {
            owner.kind = "Deployment".to_owned();
            owner.name = d.name.clone();
        }
    }
}

/// A Kubernetes cluster: search provider and status source.
pub struct Kubernetes {
    cfg: KubernetesConfig,
    /// The configured namespaces, trimmed, without empty names and duplicates.
    namespaces: Vec<String>,
    http: Http,
    /// The same connection without retries, for the status.
    check: Http,
    ctx: Ctx,
    cache: Cache<Inventory>,
    clock: Clock,
    /// A token the API server rejected is not sent on every search and poll.
    guard: SignInGuard,
}

impl std::fmt::Debug for Kubernetes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kubernetes")
            .field("name", &self.cfg.name)
            .field("namespaces", &self.namespaces)
            .finish_non_exhaustive()
    }
}

impl Kubernetes {
    pub fn new(cfg: KubernetesConfig, ctx: Ctx) -> Result<Arc<Self>, ProviderError> {
        Self::with_clock(cfg, ctx, Utc::now)
    }

    /// Like [`Kubernetes::new`], with another time source.
    pub fn with_clock(
        cfg: KubernetesConfig,
        ctx: Ctx,
        clock: Clock,
    ) -> Result<Arc<Self>, ProviderError> {
        let (http, check) = common::clients(&KIND, &cfg.common(), &cfg.url)?;
        let mut namespaces: Vec<String> = Vec::new();
        for ns in cfg.namespaces.iter().map(|n| n.trim()) {
            if !ns.is_empty() && !namespaces.iter().any(|n| n == ns) {
                namespaces.push(ns.to_owned());
            }
        }
        Ok(Arc::new(Self {
            cfg,
            namespaces,
            http,
            check,
            ctx,
            cache: Cache::new(KIND.inventory_ttl),
            clock,
            guard: SignInGuard::new(Credential::Token),
        }))
    }

    fn common(&self) -> CommonFields<'_> {
        self.cfg.common()
    }

    /// The `Authorization` value of the service account token.
    async fn bearer(&self) -> Result<SecretString, ProviderError> {
        let token = self
            .ctx
            .credential(&self.cfg, "token", self.cfg.token.as_ref())
            .await?;
        // The bare token as well: an error message may echo it without the scheme.
        self.http.set_secret("kubernetes-token", token.expose());
        let bearer = SecretString::new(format!("Bearer {}", token.expose()));
        // A 401 rejects the token; a 403 only says that its role lacks a permission.
        self.guard.check(&bearer, &self.ctx)?;
        Ok(bearer)
    }

    fn authorized(
        &self,
        builder: RequestBuilder,
        bearer: &SecretString,
    ) -> Result<RequestBuilder, NetError> {
        self.http.secret_header(
            builder.header(header::ACCEPT, "application/json"),
            "Authorization",
            bearer.expose(),
        )
    }

    /// `<group>[/namespaces/<ns>]/<tail…>`, each segment percent-encoded.
    fn api(&self, group: &str, namespace: Option<&str>, tail: &[&str]) -> Result<Url, NetError> {
        let mut url = self.http.url(group)?;
        {
            let mut segments = url.path_segments_mut().map_err(|()| {
                NetError::Config("the Kubernetes address cannot take a path".to_owned())
            })?;
            if let Some(ns) = namespace {
                segments.extend(["namespaces", ns]);
            }
            segments.extend(tail);
        }
        Ok(url)
    }

    async fn list<T: DeserializeOwned>(
        &self,
        http: &Http,
        group: &str,
        namespace: Option<&str>,
        resource: &str,
        query: Option<(&str, &str)>,
        bearer: &SecretString,
    ) -> Result<Vec<T>, NetError> {
        let mut url = self.api(group, namespace, &[resource])?;
        if let Some((key, value)) = query {
            url.query_pairs_mut().append_pair(key, value);
        }
        let req = self.authorized(http.request_url(Method::GET, url), bearer)?;
        let list: List<T> = self.guard.note(bearer, http.json(req).await)?;
        Ok(list.items.unwrap_or_default())
    }

    /// A namespaced list: of the whole cluster, or of each configured namespace (in parallel).
    /// Each answer on its own, with the namespace it was asked in.
    async fn namespaced<T: DeserializeOwned>(
        &self,
        http: &Http,
        group: &str,
        resource: &str,
        query: Option<(&str, &str)>,
        bearer: &SecretString,
    ) -> Answers<T> {
        if self.namespaces.is_empty() {
            return vec![(
                None,
                self.list(http, group, None, resource, query, bearer).await,
            )];
        }
        let lists = futures::future::join_all(
            self.namespaces
                .iter()
                .map(|ns| self.list::<T>(http, group, Some(ns), resource, query, bearer)),
        )
        .await;
        self.namespaces
            .iter()
            .cloned()
            .map(Some)
            .zip(lists)
            .collect()
    }

    /// The six lists. One that fails becomes a [`Gap`]; only when none answers (no answer,
    /// rejected token) is the whole fetch an error.
    async fn fetch(&self, http: &Http) -> Result<Inventory, ProviderError> {
        let bearer = self.bearer().await?;
        let b = &bearer;
        let (nodes, deployments, statefulsets, daemonsets, pods, ingresses) = tokio::join!(
            self.list::<RawNode>(http, CORE, None, resource::NODES, None, b),
            self.namespaced::<RawWorkload>(http, APPS, resource::DEPLOYMENTS, None, b),
            self.namespaced::<RawWorkload>(http, APPS, resource::STATEFULSETS, None, b),
            self.namespaced::<RawWorkload>(http, APPS, resource::DAEMONSETS, None, b),
            self.namespaced::<RawPod>(http, CORE, resource::PODS, Some(POD_SELECTOR), b),
            self.namespaced::<RawIngress>(http, NETWORKING, resource::INGRESSES, None, b),
        );
        let mut parts = Parts::default();
        let nodes = match nodes {
            // An account bound to a few namespaces may not see the cluster's nodes.
            Err(e) if e.kind() == ErrorKind::Forbidden && !self.namespaces.is_empty() => {
                tracing::debug!(error = %e, "nodes are not visible to the account; left out");
                parts.first_error.get_or_insert(e);
                Vec::new()
            }
            other => parts.take(resource::NODES, vec![(None, other)]),
        };
        let mut workloads = Vec::new();
        for (kind, resource, list) in [
            (WorkloadKind::Deployment, resource::DEPLOYMENTS, deployments),
            (
                WorkloadKind::StatefulSet,
                resource::STATEFULSETS,
                statefulsets,
            ),
            (WorkloadKind::DaemonSet, resource::DAEMONSETS, daemonsets),
        ] {
            workloads.extend(
                parts
                    .take(resource, list)
                    .into_iter()
                    .filter_map(|w| Workload::from_raw(kind, w)),
            );
        }
        let pods: Vec<Pod> = parts
            .take(resource::PODS, pods)
            .into_iter()
            .filter_map(Pod::from_raw)
            .collect();
        let ingresses = parts
            .take(resource::INGRESSES, ingresses)
            .into_iter()
            .filter_map(Ingress::from_raw)
            .collect();
        if parts.answered == 0
            && let Some(e) = parts.first_error
        {
            return Err(e.into());
        }
        for g in &parts.gaps {
            tracing::debug!(namespace = ?g.namespace, resource = g.resource, error = %g.error, "list not readable; the last answer is kept");
        }
        let mut inventory = Inventory {
            nodes: nodes.into_iter().filter_map(Node::from_raw).collect(),
            workloads,
            pods,
            ingresses,
            gaps: parts.gaps,
            parts: parts.times,
        };
        if let Some(previous) = self.cache.last() {
            inventory.carry_over(&previous, self.cache.max_age());
        }
        // After the carry-over: new pods of a namespace whose deployments were taken over
        // still show their deployment.
        resolve_owners(&mut inventory.pods, &inventory.workloads);
        Ok(inventory)
    }

    /// Everything in the cluster (cached).
    pub async fn inventory(&self) -> Result<Arc<Inventory>, ProviderError> {
        self.cache.get(|| self.fetch(&self.http)).await
    }

    /// One check per namespace (or the cluster) whose lists could not be read: unknown, since
    /// nothing is known of what is in it.
    fn gap_checks(&self, gaps: &[Gap]) -> Vec<Check> {
        let ctx = &self.ctx;
        let mut by_namespace: BTreeMap<Option<&str>, Vec<&Gap>> = BTreeMap::new();
        for g in gaps {
            by_namespace
                .entry(g.namespace.as_deref())
                .or_default()
                .push(g);
        }
        by_namespace
            .into_iter()
            .map(|(namespace, gaps)| {
                let resources: Vec<&str> = gaps.iter().map(|g| g.resource).collect();
                let detail = format!(
                    "{}: {} ({})",
                    ctx.tr("nicht lesbar", "not readable"),
                    resources.join(", "),
                    gaps.first().map_or("", |g| g.error.as_str())
                );
                let (id, title) = match namespace {
                    Some(ns) => (format!("namespace/{ns}"), ns.to_owned()),
                    None => ("cluster".to_owned(), "Cluster".to_owned()),
                };
                Check::new(id, title, Health::Unknown).detail(detail)
            })
            .collect()
    }

    fn copy_name(&self, name: &str) -> Action {
        Action::copy(
            "copy-name",
            self.ctx.tr("Namen kopieren", "Copy name"),
            name.to_owned(),
        )
    }

    /// Copies `kubectl -n <namespace> logs <target> --all-containers` (Kubernetes names need
    /// no quoting in a shell).
    fn copy_logs_command(&self, namespace: &str, target: &str) -> Action {
        Action::copy(
            "copy-logs-command",
            self.ctx.tr(
                "kubectl-Befehl für Logs kopieren",
                "Copy kubectl logs command",
            ),
            format!("kubectl -n {namespace} logs {target} --all-containers"),
        )
        .with_icon(Icon::Builtin("terminal".to_owned()))
    }

    fn node_item(&self, n: &Node) -> Item {
        let ctx = &self.ctx;
        let mut parts = vec![ctx.tr("Knoten", "Node").to_owned()];
        if !n.roles.is_empty() {
            parts.push(n.roles.join(", "));
        }
        if let Some(v) = &n.kubelet_version {
            parts.push(v.clone());
        }
        let badge = match n.ready.as_str() {
            "True" => Badge::new(ctx.tr("bereit", "ready"), Tone::Ok),
            "False" => Badge::new(ctx.tr("nicht bereit", "not ready"), Tone::Error),
            _ => Badge::new(ctx.tr("unbekannt", "unknown"), Tone::Warning),
        };
        let mut item = Item::new(n.id(), n.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("server".to_owned()))
            .badge(badge)
            .action(self.copy_name(&n.name));
        if n.unschedulable {
            item = item.badge(Badge::new(ctx.tr("gesperrt", "cordoned"), Tone::Warning));
        }
        for r in &n.roles {
            item = item.keyword(r.clone());
        }
        if let Some(ip) = &n.internal_ip {
            item = item.keyword(ip.clone());
        }
        let mut rows = vec![
            (
                ctx.tr("Typ", "Type").to_owned(),
                ctx.tr("Knoten", "Node").to_owned(),
            ),
            ("Ready".to_owned(), n.ready.clone()),
        ];
        if let Some(r) = &n.reason
            && !n.is_ready()
        {
            rows.push((ctx.tr("Grund", "Reason").to_owned(), r.clone()));
        }
        if !n.roles.is_empty() {
            rows.push((ctx.tr("Rollen", "Roles").to_owned(), n.roles.join(", ")));
        }
        for (key, value) in [
            ("Kubelet", &n.kubelet_version),
            (ctx.tr("Betriebssystem", "OS"), &n.os_image),
            (ctx.tr("Architektur", "Architecture"), &n.architecture),
            (ctx.tr("Interne IP", "Internal IP"), &n.internal_ip),
        ] {
            if let Some(v) = value {
                rows.push((key.to_owned(), v.clone()));
            }
        }
        item.preview(Preview::Table(rows))
    }

    fn ready_text(&self, w: &Workload) -> String {
        format!(
            "{}/{} {}",
            w.ready,
            w.desired,
            self.ctx.tr("bereit", "ready")
        )
    }

    fn workload_item(&self, w: &Workload) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let subtitle = format!(
            "{} · {} · {}",
            w.kind.label(),
            w.namespace,
            self.ready_text(w)
        );
        let args = json!({"kind": w.kind.key(), "namespace": w.namespace, "name": w.name});
        let mut item = Item::new(w.id(), w.name.clone())
            .subtitle(subtitle)
            .icon(Icon::Builtin(w.kind.icon().to_owned()))
            .keyword(w.namespace.clone())
            .keyword(w.kind.key())
            .action(self.copy_name(&w.name))
            .action(self.copy_logs_command(&w.namespace, &format!("{}/{}", w.kind.key(), w.name)))
            .action(
                Action::invoke(
                    RESTART,
                    ctx.tr("Neu ausrollen (Rollout-Restart)", "Rollout restart"),
                    Risk::Dangerous,
                    args.clone(),
                )
                .with_icon(Icon::Builtin("restart".to_owned())),
            );
        match (w.desired, w.health()) {
            (0, _) => {
                item = item.badge(Badge::new(
                    ctx.tr("auf 0 skaliert", "scaled to 0"),
                    Tone::Neutral,
                ))
            }
            (_, Health::Degraded) => {
                item = item.badge(Badge::new(
                    ctx.tr("beeinträchtigt", "degraded"),
                    Tone::Warning,
                ));
            }
            (_, Health::Down) => {
                item = item.badge(Badge::new(ctx.tr("ausgefallen", "down"), Tone::Error))
            }
            _ => {}
        }
        if w.kind.scalable() {
            // Scaling down stops a running pod.
            let mut scale = |id: &str, target: u32, risk: Risk| {
                let title = if de {
                    format!("Skalieren auf {target}")
                } else {
                    format!("Scale to {target}")
                };
                let mut a = args.clone();
                a["replicas"] = json!(target);
                item.actions.push(Action::invoke(id, title, risk, a));
            };
            if let Some(up) = w.desired.checked_add(1) {
                scale(SCALE_UP, up, Risk::Change);
            }
            if let Some(down) = w.desired.checked_sub(1) {
                scale(SCALE_DOWN, down, Risk::Dangerous);
            }
        }
        let mut rows = vec![
            (ctx.tr("Typ", "Type").to_owned(), w.kind.label().to_owned()),
            ("Namespace".to_owned(), w.namespace.clone()),
            (
                ctx.tr("Gewünscht", "Desired").to_owned(),
                w.desired.to_string(),
            ),
            (
                ctx.tr("Vorhanden", "Current").to_owned(),
                w.current.to_string(),
            ),
            (ctx.tr("Bereit", "Ready").to_owned(), w.ready.to_string()),
            (
                ctx.tr("Verfügbar", "Available").to_owned(),
                w.available.to_string(),
            ),
            (
                ctx.tr("Aktuell", "Up to date").to_owned(),
                w.updated.to_string(),
            ),
        ];
        if !w.images.is_empty() {
            rows.push(("Images".to_owned(), w.images.join(", ")));
        }
        item.preview(Preview::Table(rows))
    }

    fn pod_item(&self, p: &Pod, problem: &PodProblem) -> Item {
        let ctx = &self.ctx;
        let text = problem.text(ctx);
        let mut parts = vec!["Pod".to_owned(), p.namespace.clone(), text.clone()];
        if let Some(o) = &p.controller {
            parts.push(format!("{} {}", o.kind, o.name));
        }
        let mut item = Item::new(p.id(), p.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("container".to_owned()))
            .badge(Badge::new(text.clone(), problem.tone()))
            .keyword(p.namespace.clone())
            .keyword("pod")
            .action(self.copy_name(&p.name))
            .action(self.copy_logs_command(&p.namespace, &p.name));
        if let Some(o) = &p.controller {
            item = item.keyword(o.name.clone());
            item = item.action(
                Action::invoke(
                    DELETE_POD,
                    ctx.tr("Pod löschen (Neustart)", "Delete pod (restart)"),
                    Risk::Dangerous,
                    json!({"namespace": p.namespace, "name": p.name}),
                )
                .with_icon(Icon::Builtin("trash".to_owned())),
            );
        }
        let mut rows = vec![
            (ctx.tr("Typ", "Type").to_owned(), "Pod".to_owned()),
            ("Namespace".to_owned(), p.namespace.clone()),
            ("Phase".to_owned(), p.phase.clone()),
            ("Problem".to_owned(), text),
            (
                ctx.tr("Neustarts", "Restarts").to_owned(),
                p.restarts.to_string(),
            ),
        ];
        if let Some(o) = &p.controller {
            rows.push((
                ctx.tr("Gehört zu", "Owned by").to_owned(),
                format!("{} {}", o.kind, o.name),
            ));
        }
        if let Some(n) = &p.node {
            rows.push((ctx.tr("Knoten", "Node").to_owned(), n.clone()));
        }
        if let Some(m) = &p.message {
            rows.push((ctx.tr("Meldung", "Message").to_owned(), m.clone()));
        }
        item.preview(Preview::Table(rows))
    }

    fn ingress_item(&self, i: &Ingress) -> Item {
        let ctx = &self.ctx;
        let de = ctx.german;
        let mut parts = vec!["Ingress".to_owned(), i.namespace.clone()];
        if let Some(first) = i.hosts.first() {
            parts.push(match i.hosts.len() {
                1 => first.host.clone(),
                n => format!("{} +{}", first.host, n - 1),
            });
        }
        let mut item = Item::new(i.id(), i.name.clone())
            .subtitle(parts.join(" · "))
            .icon(Icon::Builtin("globe".to_owned()))
            .keyword(i.namespace.clone());
        if i.hosts.iter().any(|h| h.tls) {
            item = item.badge(Badge::new("TLS", Tone::Ok));
        }
        let urls: Vec<(&IngressHost, String)> = i
            .hosts
            .iter()
            .filter_map(|h| h.url().map(|u| (h, u)))
            .collect();
        for (n, (h, url)) in urls.iter().enumerate() {
            let (id, title) = if n == 0 {
                ("open".to_owned(), ctx.tr("Öffnen", "Open").to_owned())
            } else if de {
                (format!("open-{}", n + 1), format!("{} öffnen", h.host))
            } else {
                (format!("open-{}", n + 1), format!("Open {}", h.host))
            };
            item = item.action(Action::new(
                id,
                title,
                Risk::Safe,
                ActionKind::Open {
                    target: url.clone(),
                },
            ));
        }
        if let Some((_, url)) = urls.first() {
            item = item.action(Action::copy(
                "copy-url",
                ctx.tr("Adresse kopieren", "Copy address"),
                url.clone(),
            ));
        }
        item = item.action(self.copy_name(&i.name));
        for h in &i.hosts {
            item = item.keyword(h.host.clone());
        }
        if let Some(c) = &i.class {
            item = item.keyword(c.clone());
        }
        let mut rows = vec![
            (ctx.tr("Typ", "Type").to_owned(), "Ingress".to_owned()),
            ("Namespace".to_owned(), i.namespace.clone()),
        ];
        if let Some(c) = &i.class {
            rows.push((ctx.tr("Klasse", "Class").to_owned(), c.clone()));
        }
        if !i.hosts.is_empty() {
            let hosts: Vec<String> = i
                .hosts
                .iter()
                .map(|h| {
                    if h.tls {
                        format!("{} (TLS)", h.host)
                    } else {
                        h.host.clone()
                    }
                })
                .collect();
            rows.push(("Hosts".to_owned(), hosts.join(", ")));
        }
        item.preview(Preview::Table(rows))
    }

    /// The namespaces of the lists at hand (no request of their own), each with what is in it
    /// and a step into its objects: the query `<keyword> <namespace> `.
    fn namespace_items(&self, inv: &Inventory, keyword: &str, now: DateTime<Utc>) -> Vec<Item> {
        let ctx = &self.ctx;
        // Workloads, ingresses, pods with a problem.
        let mut counts: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new();
        for w in &inv.workloads {
            counts.entry(&w.namespace).or_default().0 += 1;
        }
        for i in &inv.ingresses {
            counts.entry(&i.namespace).or_default().1 += 1;
        }
        for p in &inv.pods {
            let entry = counts.entry(&p.namespace).or_default();
            if p.problem(now).is_some() {
                entry.2 += 1;
            }
        }
        // Objects without a namespace (a malformed answer) belong to none.
        counts.remove("");
        counts
            .into_iter()
            .map(|(ns, (workloads, ingresses, bad))| {
                let mut parts = vec![
                    "Namespace".to_owned(),
                    format!("{workloads} {}", ctx.tr("Workloads", "workloads")),
                ];
                if ingresses > 0 {
                    parts.push(format!("{ingresses} Ingress"));
                }
                let mut item = Item::new(format!("namespace/{ns}"), ns.to_owned())
                    .subtitle(parts.join(" · "))
                    .icon(Icon::Builtin("folder".to_owned()))
                    .keyword("namespace")
                    .action(Action::new(
                        "show",
                        ctx.tr("Inhalt zeigen", "Show contents"),
                        Risk::Safe,
                        ActionKind::SetQuery {
                            text: format!("{keyword} {ns} "),
                        },
                    ))
                    .action(self.copy_name(ns));
                if bad > 0 {
                    let text = if ctx.german {
                        format!("{bad} Pods mit Problemen")
                    } else {
                        format!("{bad} pods with problems")
                    };
                    item = item.badge(Badge::new(text, Tone::Warning));
                }
                item
            })
            .collect()
    }

    /// The workload an action is for, checked against the inventory.
    fn workload<'a>(
        inv: &'a Inventory,
        item_id: &str,
        args: &Value,
    ) -> Result<&'a Workload, ProviderError> {
        let w = inv
            .workloads
            .iter()
            .find(|w| w.id() == item_id)
            .ok_or_else(|| {
                ProviderError::invalid(format!("{item_id} is no longer in the cluster"))
            })?;
        let arg = |key: &str| args.get(key).and_then(Value::as_str);
        let matches = arg("kind") == Some(w.kind.key())
            && arg("namespace") == Some(w.namespace.as_str())
            && arg("name") == Some(w.name.as_str());
        if !matches {
            return Err(ProviderError::invalid(
                "the action does not belong to this workload",
            ));
        }
        Ok(w)
    }

    /// The pod an action is for, checked against the inventory.
    fn pod<'a>(inv: &'a Inventory, item_id: &str, args: &Value) -> Result<&'a Pod, ProviderError> {
        let p = inv.pods.iter().find(|p| p.id() == item_id).ok_or_else(|| {
            ProviderError::invalid(format!("{item_id} is no longer in the cluster"))
        })?;
        let arg = |key: &str| args.get(key).and_then(Value::as_str);
        if arg("namespace") != Some(p.namespace.as_str()) || arg("name") != Some(p.name.as_str()) {
            return Err(ProviderError::invalid(
                "the action does not belong to this pod",
            ));
        }
        Ok(p)
    }

    /// Sends a patch of `content_type` to `url`.
    async fn patch(&self, url: Url, content_type: &str, body: &Value) -> Result<(), ProviderError> {
        let bearer = self.bearer().await?;
        let req = self
            .http
            .request_url(Method::PATCH, url)
            .header(header::CONTENT_TYPE, content_type)
            .body(body.to_string());
        self.guard.note(
            &bearer,
            self.http.send(self.authorized(req, &bearer)?).await,
        )?;
        Ok(())
    }

    /// `kubectl rollout restart`: a new annotation on the pod template rolls out new pods.
    async fn restart(&self, w: &Workload) -> Result<String, ProviderError> {
        let now = (self.clock)().to_rfc3339_opts(SecondsFormat::Secs, true);
        let body = json!({"spec": {"template": {"metadata": {"annotations": {
            "kubectl.kubernetes.io/restartedAt": now
        }}}}});
        let url = self.api(APPS, Some(&w.namespace), &[w.kind.resource(), &w.name])?;
        self.patch(url, "application/strategic-merge-patch+json", &body)
            .await?;
        Ok(if self.ctx.german {
            format!("{}: Rollout-Restart angefordert", w.name)
        } else {
            format!("{}: rollout restart requested", w.name)
        })
    }

    /// Sets the replicas through the `scale` subresource; the target must be the current count
    /// plus or minus one, as the action promised, and never below 0.
    async fn scale(&self, w: &Workload, up: bool, args: &Value) -> Result<String, ProviderError> {
        if !w.kind.scalable() {
            return Err(ProviderError::invalid(format!(
                "a {} cannot be scaled",
                w.kind.label()
            )));
        }
        let target = if up {
            w.desired.checked_add(1)
        } else {
            w.desired.checked_sub(1)
        }
        .ok_or_else(|| ProviderError::invalid("the replicas cannot go below 0"))?;
        if args.get("replicas").and_then(Value::as_u64) != Some(u64::from(target)) {
            return Err(ProviderError::invalid(
                "the replica count changed since the search; search again",
            ));
        }
        let url = self.api(
            APPS,
            Some(&w.namespace),
            &[w.kind.resource(), &w.name, "scale"],
        )?;
        self.patch(
            url,
            "application/merge-patch+json",
            &json!({"spec": {"replicas": target}}),
        )
        .await?;
        Ok(if self.ctx.german {
            format!("{}: auf {target} skaliert", w.name)
        } else {
            format!("{}: scaled to {target}", w.name)
        })
    }

    /// Deletes a pod so its controller starts a new one.
    async fn delete_pod(&self, p: &Pod) -> Result<String, ProviderError> {
        if p.controller.is_none() {
            return Err(ProviderError::invalid(
                "the pod has no controller that would replace it",
            ));
        }
        let bearer = self.bearer().await?;
        let url = self.api(CORE, Some(&p.namespace), &["pods", &p.name])?;
        let req = self.authorized(self.http.request_url(Method::DELETE, url), &bearer)?;
        self.guard.note(&bearer, self.http.send(req).await)?;
        Ok(if self.ctx.german {
            format!("{}: gelöscht, der Controller startet ihn neu", p.name)
        } else {
            format!("{}: deleted; its controller starts a new one", p.name)
        })
    }
}

/// The search provider of a cluster.
#[derive(Debug, Clone)]
pub struct KubernetesProvider(pub Arc<Kubernetes>);

#[async_trait]
impl Provider for KubernetesProvider {
    fn info(&self) -> ProviderInfo {
        common::provider_info(&KIND, &self.0.common())
    }

    async fn search(&self, query: &Query) -> Result<Vec<Item>, ProviderError> {
        if query.is_empty() && query.keyword.is_none() {
            return Ok(Vec::new());
        }
        let k = &self.0;
        let inv = k.inventory().await?;
        let stale = k.cache.stale();
        // Objects of a list taken over from an earlier answer are stale as well.
        let mark = |item: Item, carried: bool| common::mark_stale_one(item, carried, &k.ctx);
        let mut out: Vec<Item> = Vec::new();
        out.extend(
            inv.nodes
                .iter()
                .map(|n| mark(k.node_item(n), inv.carried(resource::NODES, ""))),
        );
        out.extend(inv.workloads.iter().map(|w| {
            mark(
                k.workload_item(w),
                inv.carried(w.kind.resource(), &w.namespace),
            )
        }));
        out.extend(inv.ingresses.iter().map(|i| {
            mark(
                k.ingress_item(i),
                inv.carried(resource::INGRESSES, &i.namespace),
            )
        }));
        // Pods come and go; only those with a problem, and only when the cluster is asked. The
        // namespaces as well, to step into one.
        if let Some(keyword) = &query.keyword {
            let now = (k.clock)();
            out.extend(inv.pods.iter().filter_map(|p| {
                p.problem(now).map(|pr| {
                    mark(
                        k.pod_item(p, &pr),
                        inv.carried(resource::PODS, &p.namespace),
                    )
                })
            }));
            out.extend(k.namespace_items(&inv, keyword, now));
        }
        Ok(common::mark_stale(out, stale, &k.ctx))
    }

    async fn execute(
        &self,
        item_id: &str,
        command: &str,
        args: &Value,
    ) -> Result<ActionOutcome, ProviderError> {
        let k = &self.0;
        if !COMMANDS.contains(&command) {
            return Err(ProviderError::invalid(format!(
                "unknown action {command:?}"
            )));
        }
        let inv = k.inventory().await?;
        let msg = match command {
            RESTART => {
                k.restart(Kubernetes::workload(&inv, item_id, args)?)
                    .await?
            }
            SCALE_UP | SCALE_DOWN => {
                let w = Kubernetes::workload(&inv, item_id, args)?;
                k.scale(w, command == SCALE_UP, args).await?
            }
            _ => k.delete_pod(Kubernetes::pod(&inv, item_id, args)?).await?,
        };
        k.cache.invalidate();
        Ok(ActionOutcome::message(msg).refreshed())
    }
}

#[async_trait]
impl StatusSource for Kubernetes {
    fn id(&self) -> String {
        common::provider_id(&KIND, &self.cfg.name)
    }

    fn name(&self) -> String {
        common::display_name(&KIND, &self.cfg.name)
    }

    fn interval(&self) -> Duration {
        common::poll_interval(&KIND, &self.common())
    }

    async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
        // The status asks now (once, without retries); the search keeps the last answer.
        let inv = self.cache.get_fresh(|| self.fetch(&self.check)).await?;
        let ctx = &self.ctx;
        let now = (self.clock)();
        let mut out = self.gap_checks(&inv.gaps);
        for n in &inv.nodes {
            let mut c = Check::new(
                n.id(),
                n.name.clone(),
                if n.is_ready() {
                    Health::Ok
                } else {
                    Health::Down
                },
            );
            if !n.is_ready() {
                let what = ctx.tr("nicht bereit", "not ready");
                c = c.detail(match &n.reason {
                    Some(r) => format!("{what}: {r}"),
                    None => what.to_owned(),
                });
            }
            out.push(c);
        }
        for w in &inv.workloads {
            out.push(
                Check::new(w.id(), format!("{}/{}", w.namespace, w.name), w.health())
                    .detail(format!("{} · {}", w.kind.label(), self.ready_text(w))),
            );
        }
        for p in &inv.pods {
            if let Some(problem) = p.problem(now) {
                out.push(
                    Check::new(
                        p.id(),
                        format!("{}/{}", p.namespace, p.name),
                        Health::Degraded,
                    )
                    .detail(format!("Pod · {}", problem.text(ctx))),
                );
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{CredentialStore, MemoryStore, Secrets};
    use wiremock::matchers::{body_json, header, method, path, path_regex};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const NODES: &str = r#"{"kind":"NodeList","items":[
        {"metadata":{"name":"k3s-1","labels":{"node-role.kubernetes.io/control-plane":"true","kubernetes.io/os":"linux"}},
         "status":{"conditions":[{"type":"MemoryPressure","status":"False"},{"type":"Ready","status":"True","reason":"KubeletReady"}],
                   "nodeInfo":{"kubeletVersion":"v1.30.4+k3s1","osImage":"Debian GNU/Linux 12","architecture":"amd64"},
                   "addresses":[{"type":"InternalIP","address":"192.0.2.11"},{"type":"Hostname","address":"k3s-1"}]}},
        {"metadata":{"name":"k3s-2"},"spec":{"unschedulable":true},
         "status":{"conditions":[{"type":"Ready","status":"Unknown","reason":"NodeStatusUnknown","message":"Kubelet stopped posting node status."}]}},
        {"metadata":{"name":"k3s-3"},"status":{"conditions":[{"type":"Ready","status":"False","reason":"KubeletNotReady"}]}}
    ]}"#;

    const DEPLOYMENTS: &str = r#"{"items":[
        {"metadata":{"name":"web","namespace":"apps"},
         "spec":{"replicas":3,"template":{"spec":{"containers":[{"name":"web","image":"registry.example.internal/web:1.2"}]}}},
         "status":{"replicas":3,"readyReplicas":2,"availableReplicas":2,"updatedReplicas":3}},
        {"metadata":{"name":"api","namespace":"apps"},"spec":{"replicas":2},
         "status":{"replicas":2,"readyReplicas":2,"availableReplicas":2,"updatedReplicas":2}},
        {"metadata":{"name":"broken","namespace":"apps"},"spec":{"replicas":1},"status":{"replicas":1,"unavailableReplicas":1}},
        {"metadata":{"name":"idle","namespace":"apps"},"spec":{"replicas":0},"status":{}}
    ]}"#;

    const STATEFULSETS: &str = r#"{"items":[
        {"metadata":{"name":"db","namespace":"data"},"spec":{"replicas":1},
         "status":{"replicas":1,"readyReplicas":1,"currentReplicas":1,"updatedReplicas":1}}
    ]}"#;

    const DAEMONSETS: &str = r#"{"items":[
        {"metadata":{"name":"agent","namespace":"kube-system"},
         "status":{"currentNumberScheduled":3,"desiredNumberScheduled":3,"numberReady":2,"numberAvailable":2,"updatedNumberScheduled":3}}
    ]}"#;

    /// At [`now`]: a crash loop, a healthy pod, a pod pending for 10 minutes, one pending for 2,
    /// an image pull failure, an evicted pod without controller and a finished job.
    const PODS: &str = r#"{"items":[
        {"metadata":{"name":"web-5d4f8c7b9-abcde","namespace":"apps","creationTimestamp":"2026-10-15T08:00:00Z",
                     "ownerReferences":[{"kind":"ReplicaSet","name":"web-5d4f8c7b9","controller":true}]},
         "spec":{"nodeName":"k3s-1"},
         "status":{"phase":"Running","containerStatuses":[{"name":"web","restartCount":12,"ready":false,
                   "state":{"waiting":{"reason":"CrashLoopBackOff","message":"back-off 5m0s"}},
                   "lastState":{"terminated":{"reason":"Error","finishedAt":"2026-10-15T11:58:00Z"}}}]}},
        {"metadata":{"name":"web-5d4f8c7b9-fghij","namespace":"apps","creationTimestamp":"2026-10-15T08:00:00Z",
                     "ownerReferences":[{"kind":"ReplicaSet","name":"web-5d4f8c7b9","controller":true}]},
         "status":{"phase":"Running","containerStatuses":[{"restartCount":0,"ready":true,"state":{"running":{}}}]}},
        {"metadata":{"name":"api-7c9d4-xyz12","namespace":"apps","creationTimestamp":"2026-10-15T11:50:00Z",
                     "ownerReferences":[{"kind":"ReplicaSet","name":"api-7c9d4","controller":true}]},
         "status":{"phase":"Pending","containerStatuses":[{"restartCount":0,"state":{"waiting":{"reason":"ContainerCreating"}}}]}},
        {"metadata":{"name":"api-7c9d4-new12","namespace":"apps","creationTimestamp":"2026-10-15T11:58:00Z",
                     "ownerReferences":[{"kind":"ReplicaSet","name":"api-7c9d4","controller":true}]},
         "status":{"phase":"Pending"}},
        {"metadata":{"name":"broken-6b8f9-qq123","namespace":"apps","creationTimestamp":"2026-10-15T11:59:00Z",
                     "ownerReferences":[{"kind":"ReplicaSet","name":"broken-6b8f9","controller":true}]},
         "status":{"phase":"Pending","containerStatuses":[{"restartCount":0,"state":{"waiting":{"reason":"ImagePullBackOff"}}}]}},
        {"metadata":{"name":"debug","namespace":"apps","creationTimestamp":"2026-10-14T00:00:00Z"},
         "status":{"phase":"Failed","reason":"Evicted","message":"The node was low on resource: memory."}},
        {"metadata":{"name":"migrate-abc12","namespace":"apps",
                     "ownerReferences":[{"kind":"Job","name":"migrate","controller":true}]},
         "status":{"phase":"Succeeded"}}
    ]}"#;

    const INGRESSES: &str = r#"{"items":[
        {"metadata":{"name":"web","namespace":"apps"},
         "spec":{"ingressClassName":"traefik","rules":[{"host":"web.example.internal"},{"host":"www.example.internal"}],
                 "tls":[{"hosts":["web.example.internal"],"secretName":"web-tls"}]}},
        {"metadata":{"name":"plain","namespace":"apps"},
         "spec":{"rules":[{"host":"plain.example.internal"},{"host":"*.wild.example.internal"}]}},
        {"metadata":{"name":"hostless","namespace":"apps"},
         "spec":{"defaultBackend":{"service":{"name":"x","port":{"number":80}}}}}
    ]}"#;

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-10-15T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    /// A cluster at `<server><base>` with the token `abc-123` (unless `token` is false) and the
    /// further keys `extra`.
    async fn instance(
        german: bool,
        base: &str,
        token: bool,
        extra: &str,
    ) -> (MockServer, KubernetesProvider) {
        let server = MockServer::start().await;
        let store = Arc::new(MemoryStore::default());
        if token {
            store
                .write("scry/k8s", &SecretString::new("abc-123"), None)
                .unwrap();
        }
        let ctx = Ctx {
            secrets: Secrets::new(store, None),
            german,
        };
        let toml = format!(
            "[[integrations.kubernetes]]\nname = \"k3s\"\nurl = \"{}{base}\"\ntoken = \"credman:scry/k8s\"\n{extra}",
            server.uri()
        );
        let loaded = scry_config::load_str(&toml);
        let cfg = loaded
            .config
            .integrations
            .kubernetes
            .into_iter()
            .next()
            .unwrap();
        let k = Kubernetes::with_clock(cfg, ctx, now).unwrap();
        (server, KubernetesProvider(k))
    }

    async fn setup_with(german: bool, extra: &str) -> (MockServer, KubernetesProvider) {
        instance(german, "", true, extra).await
    }

    async fn setup(german: bool) -> (MockServer, KubernetesProvider) {
        setup_with(german, "").await
    }

    fn q(text: &str) -> Query {
        Query {
            raw: format!("k8s {text}"),
            text: text.into(),
            keyword: Some("k8s".into()),
            generation: 1,
        }
    }

    async fn mock_list(server: &MockServer, p: &str, body: &str) {
        Mock::given(method("GET"))
            .and(path(p))
            .and(header("Authorization", "Bearer abc-123"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json"),
            )
            .mount(server)
            .await;
    }

    async fn mock_cluster(server: &MockServer) {
        mock_list(server, "/api/v1/nodes", NODES).await;
        mock_list(server, "/apis/apps/v1/deployments", DEPLOYMENTS).await;
        mock_list(server, "/apis/apps/v1/statefulsets", STATEFULSETS).await;
        mock_list(server, "/apis/apps/v1/daemonsets", DAEMONSETS).await;
        mock_list(server, "/api/v1/pods", PODS).await;
        mock_list(server, "/apis/networking.k8s.io/v1/ingresses", INGRESSES).await;
    }

    fn ids(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.id.as_str()).collect()
    }

    fn action_ids(item: &Item) -> Vec<&str> {
        item.actions.iter().map(|a| a.id.as_str()).collect()
    }

    #[tokio::test]
    async fn lists_nodes_workloads_and_ingresses_with_fitting_actions() {
        let (server, p) = setup(true).await;
        mock_cluster(&server).await;
        let global = Query::new("web", 1);
        let items = p.search(&global).await.unwrap();
        assert_eq!(
            ids(&items),
            [
                "node/k3s-1",
                "node/k3s-2",
                "node/k3s-3",
                "deployment/apps/web",
                "deployment/apps/api",
                "deployment/apps/broken",
                "deployment/apps/idle",
                "statefulset/data/db",
                "daemonset/kube-system/agent",
                "ingress/apps/web",
                "ingress/apps/plain",
                "ingress/apps/hostless",
            ],
            "no pods without the keyword"
        );
        assert_eq!(server.received_requests().await.unwrap().len(), 6);

        let by_id = |id: &str| items.iter().find(|i| i.id == id).unwrap();
        let node = by_id("node/k3s-1");
        assert_eq!(
            node.subtitle.as_deref(),
            Some("Knoten · control-plane · v1.30.4+k3s1")
        );
        assert_eq!(node.badges[0].text, "bereit");
        assert!(node.keywords.contains(&"192.0.2.11".to_owned()));
        assert_eq!(action_ids(node), ["copy-name"]);
        let cordoned = by_id("node/k3s-2");
        assert_eq!(cordoned.badges[0].tone, Tone::Warning);
        assert_eq!(cordoned.badges[1].text, "gesperrt");

        let web = by_id("deployment/apps/web");
        assert_eq!(web.title, "web");
        assert_eq!(
            web.subtitle.as_deref(),
            Some("Deployment · apps · 2/3 bereit")
        );
        assert_eq!(web.badges[0].tone, Tone::Warning);
        assert_eq!(
            action_ids(web),
            [
                "copy-name",
                "copy-logs-command",
                "rollout.restart",
                "scale.up",
                "scale.down"
            ]
        );
        assert!(matches!(
            &web.actions[1].kind,
            ActionKind::Copy { text } if text == "kubectl -n apps logs deployment/web --all-containers"
        ));
        assert_eq!(web.actions[1].risk, Risk::Safe);
        assert_eq!(web.actions[2].risk, Risk::Dangerous);
        assert_eq!(web.actions[3].risk, Risk::Change);
        assert_eq!(web.actions[4].risk, Risk::Dangerous, "stops a pod");
        assert!(matches!(
            &web.actions[3].kind,
            ActionKind::Invoke { args, .. } if args["replicas"] == 4
        ));
        assert!(matches!(
            &web.actions[4].kind,
            ActionKind::Invoke { args, .. } if args["replicas"] == 2
        ));
        assert_eq!(
            action_ids(by_id("deployment/apps/idle")),
            [
                "copy-name",
                "copy-logs-command",
                "rollout.restart",
                "scale.up"
            ],
            "never below 0"
        );
        assert_eq!(
            action_ids(by_id("daemonset/kube-system/agent")),
            ["copy-name", "copy-logs-command", "rollout.restart"],
            "a DaemonSet has no replica count"
        );
        assert_eq!(
            by_id("daemonset/kube-system/agent").subtitle.as_deref(),
            Some("DaemonSet · kube-system · 2/3 bereit")
        );

        let ing = by_id("ingress/apps/web");
        assert_eq!(
            ing.subtitle.as_deref(),
            Some("Ingress · apps · web.example.internal +1")
        );
        assert_eq!(action_ids(ing), ["open", "open-2", "copy-url", "copy-name"]);
        assert!(matches!(
            &ing.actions[0].kind,
            ActionKind::Open { target } if target == "https://web.example.internal/"
        ));
        assert!(matches!(
            &ing.actions[1].kind,
            ActionKind::Open { target } if target == "http://www.example.internal/"
        ));
        let plain = by_id("ingress/apps/plain");
        assert_eq!(
            action_ids(plain),
            ["open", "copy-url", "copy-name"],
            "no address for a wildcard host"
        );
        assert!(
            plain
                .keywords
                .contains(&"*.wild.example.internal".to_owned())
        );
        assert_eq!(action_ids(by_id("ingress/apps/hostless")), ["copy-name"]);

        // Cached: a second search does not ask again.
        let _ = p.search(&q("")).await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 6);
        assert_eq!(p.info().keyword.as_deref(), Some("k8s"));
        assert!(p.info().remote);
        assert!(p.search(&Query::new("", 1)).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_keyword_adds_pods_with_problems() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        let items = p.search(&q("")).await.unwrap();
        let pods: Vec<_> = items.iter().filter(|i| i.id.starts_with("pod/")).collect();
        assert_eq!(
            pods.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            [
                "pod/apps/web-5d4f8c7b9-abcde",
                "pod/apps/api-7c9d4-xyz12",
                "pod/apps/broken-6b8f9-qq123",
                "pod/apps/debug",
            ]
        );
        let crash = pods[0];
        assert_eq!(
            crash.subtitle.as_deref(),
            Some("Pod · apps · CrashLoopBackOff · Deployment web")
        );
        assert_eq!(crash.badges[0].tone, Tone::Error);
        assert_eq!(
            action_ids(crash),
            ["copy-name", "copy-logs-command", "pod.delete"]
        );
        assert!(matches!(
            &crash.actions[1].kind,
            ActionKind::Copy { text } if text == "kubectl -n apps logs web-5d4f8c7b9-abcde --all-containers"
        ));
        assert_eq!(crash.actions[2].risk, Risk::Dangerous);
        assert_eq!(pods[1].badges[0].text, "pending for 10 min");
        assert_eq!(pods[3].badges[0].text, "Failed (Evicted)");
        assert_eq!(
            action_ids(pods[3]),
            ["copy-name", "copy-logs-command"],
            "nothing would replace a pod without controller"
        );

        // The namespaces of the lists, with a step into each.
        let namespaces: Vec<_> = items
            .iter()
            .filter(|i| i.id.starts_with("namespace/"))
            .collect();
        assert_eq!(
            namespaces
                .iter()
                .map(|i| i.title.as_str())
                .collect::<Vec<_>>(),
            ["apps", "data", "kube-system"]
        );
        let apps = namespaces[0];
        assert_eq!(
            apps.subtitle.as_deref(),
            Some("Namespace · 4 workloads · 3 Ingress")
        );
        assert_eq!(apps.badges[0].text, "4 pods with problems");
        assert_eq!(action_ids(apps), ["show", "copy-name"]);
        assert_eq!(
            apps.actions[0].kind,
            ActionKind::SetQuery {
                text: "k8s apps ".into()
            }
        );
        assert!(namespaces[1].badges.is_empty(), "no problems in data");
    }

    #[tokio::test]
    async fn namespaces_are_asked_one_by_one() {
        let (server, p) = setup_with(
            false,
            "namespaces = [\"apps\", \" media \", \"apps\", \"\"]\n",
        )
        .await;
        mock_list(&server, "/api/v1/nodes", NODES).await;
        mock_list(
            &server,
            "/apis/apps/v1/namespaces/apps/deployments",
            DEPLOYMENTS,
        )
        .await;
        Mock::given(method("GET"))
            .and(path_regex(r"^/apis?/.+/namespaces/(apps|media)/[a-z]+$"))
            .and(header("Authorization", "Bearer abc-123"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(r#"{"items":null}"#, "application/json"),
            )
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        assert_eq!(
            items
                .iter()
                .filter(|i| i.id.starts_with("deployment/"))
                .count(),
            4
        );
        let mut paths: Vec<String> = server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|r| r.url.path().to_owned())
            .collect();
        paths.sort();
        assert_eq!(
            paths,
            [
                "/api/v1/namespaces/apps/pods",
                "/api/v1/namespaces/media/pods",
                "/api/v1/nodes",
                "/apis/apps/v1/namespaces/apps/daemonsets",
                "/apis/apps/v1/namespaces/apps/deployments",
                "/apis/apps/v1/namespaces/apps/statefulsets",
                "/apis/apps/v1/namespaces/media/daemonsets",
                "/apis/apps/v1/namespaces/media/deployments",
                "/apis/apps/v1/namespaces/media/statefulsets",
                "/apis/networking.k8s.io/v1/namespaces/apps/ingresses",
                "/apis/networking.k8s.io/v1/namespaces/media/ingresses",
            ],
            "each namespace once, nodes of the cluster, no cluster-wide lists"
        );
    }

    #[tokio::test]
    async fn a_forbidden_namespace_is_reported_and_the_others_stay() {
        let (server, p) = setup_with(false, "namespaces = [\"apps\", \"secret\"]\n").await;
        mock_list(&server, "/api/v1/nodes", NODES).await;
        mock_list(
            &server,
            "/apis/apps/v1/namespaces/apps/deployments",
            DEPLOYMENTS,
        )
        .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/namespaces/secret/"))
            .respond_with(ResponseTemplate::new(403).set_body_raw(
                r#"{"kind":"Status","message":"pods is forbidden","reason":"Forbidden","code":403}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/namespaces/apps/"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(r#"{"items":[]}"#, "application/json"),
            )
            .mount(&server)
            .await;
        let items = p.search(&q("")).await.unwrap();
        assert!(items.iter().any(|i| i.id.starts_with("deployment/")));
        let checks = p.0.poll().await.unwrap();
        let secret = checks.iter().find(|c| c.id == "namespace/secret").unwrap();
        assert_eq!(secret.health, Health::Unknown);
        assert_eq!(secret.title, "secret");
        let detail = secret.detail.as_deref().unwrap();
        assert!(
            detail.starts_with(
                "not readable: deployments, statefulsets, daemonsets, pods, ingresses ("
            ),
            "{detail}"
        );
        assert!(checks.iter().any(|c| c.id == "node/k3s-1"), "{checks:#?}");
        assert!(checks.iter().all(|c| c.id != "namespace/apps"));
    }

    #[tokio::test]
    async fn finished_pods_are_not_asked_for() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        let _ = p.search(&q("")).await.unwrap();
        let pods = server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .find(|r| r.url.path() == "/api/v1/pods")
            .unwrap();
        assert_eq!(
            pods.url.query_pairs().collect::<Vec<_>>(),
            [("fieldSelector".into(), "status.phase!=Succeeded".into())]
        );
    }

    #[tokio::test]
    async fn forbidden_nodes_are_left_out_only_for_namespaced_accounts() {
        let (server, p) = setup_with(false, "namespaces = [\"apps\"]\n").await;
        Mock::given(method("GET"))
            .and(path("/api/v1/nodes"))
            .respond_with(ResponseTemplate::new(403).set_body_raw(
                r#"{"kind":"Status","message":"nodes is forbidden","reason":"Forbidden","code":403}"#,
                "application/json",
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"/namespaces/apps/"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(r#"{"items":[]}"#, "application/json"),
            )
            .mount(&server)
            .await;
        assert!(p.search(&q("")).await.unwrap().is_empty());

        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
    }

    fn workload_args(kind: &str, ns: &str, name: &str) -> Value {
        json!({"kind": kind, "namespace": ns, "name": name})
    }

    #[tokio::test]
    async fn rollout_restart_patches_the_pod_template() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        let body = json!({"spec": {"template": {"metadata": {"annotations": {
            "kubectl.kubernetes.io/restartedAt": "2026-10-15T12:00:00Z"
        }}}}});
        for target in [
            "/apis/apps/v1/namespaces/apps/deployments/web",
            "/apis/apps/v1/namespaces/data/statefulsets/db",
            "/apis/apps/v1/namespaces/kube-system/daemonsets/agent",
        ] {
            Mock::given(method("PATCH"))
                .and(path(target))
                .and(header("Authorization", "Bearer abc-123"))
                .and(header(
                    "Content-Type",
                    "application/strategic-merge-patch+json",
                ))
                .and(body_json(&body))
                .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
                .expect(1)
                .mount(&server)
                .await;
        }
        let out = p
            .execute(
                "deployment/apps/web",
                "rollout.restart",
                &workload_args("deployment", "apps", "web"),
            )
            .await
            .unwrap();
        assert_eq!(
            out.message.as_deref(),
            Some("web: rollout restart requested")
        );
        assert!(out.refresh);
        p.execute(
            "statefulset/data/db",
            "rollout.restart",
            &workload_args("statefulset", "data", "db"),
        )
        .await
        .unwrap();
        p.execute(
            "daemonset/kube-system/agent",
            "rollout.restart",
            &workload_args("daemonset", "kube-system", "agent"),
        )
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn scaling_patches_the_scale_subresource_and_stops_at_zero() {
        let (server, p) = setup(true).await;
        mock_cluster(&server).await;
        Mock::given(method("PATCH"))
            .and(path("/apis/apps/v1/namespaces/apps/deployments/web/scale"))
            .and(header("Authorization", "Bearer abc-123"))
            .and(header("Content-Type", "application/merge-patch+json"))
            .and(body_json(json!({"spec": {"replicas": 4}})))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("PATCH"))
            .and(path("/apis/apps/v1/namespaces/data/statefulsets/db/scale"))
            .and(body_json(json!({"spec": {"replicas": 0}})))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&server)
            .await;
        let mut args = workload_args("deployment", "apps", "web");
        args["replicas"] = json!(4);
        let out = p
            .execute("deployment/apps/web", "scale.up", &args)
            .await
            .unwrap();
        assert_eq!(out.message.as_deref(), Some("web: auf 4 skaliert"));
        assert!(out.refresh);

        let mut args = workload_args("statefulset", "data", "db");
        args["replicas"] = json!(0);
        p.execute("statefulset/data/db", "scale.down", &args)
            .await
            .unwrap();

        // Below 0, a stale count and a DaemonSet are refused before anything is sent.
        let mut args = workload_args("deployment", "apps", "idle");
        args["replicas"] = json!(-1);
        assert!(
            p.execute("deployment/apps/idle", "scale.down", &args)
                .await
                .is_err()
        );
        let mut args = workload_args("deployment", "apps", "web");
        args["replicas"] = json!(7);
        assert!(
            p.execute("deployment/apps/web", "scale.up", &args)
                .await
                .is_err()
        );
        let mut args = workload_args("daemonset", "kube-system", "agent");
        args["replicas"] = json!(4);
        assert!(
            p.execute("daemonset/kube-system/agent", "scale.up", &args)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn deleting_a_pod_leaves_the_restart_to_its_controller() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        Mock::given(method("DELETE"))
            .and(path("/api/v1/namespaces/apps/pods/web-5d4f8c7b9-abcde"))
            .and(header("Authorization", "Bearer abc-123"))
            .respond_with(ResponseTemplate::new(200).set_body_raw("{}", "application/json"))
            .expect(1)
            .mount(&server)
            .await;
        let out = p
            .execute(
                "pod/apps/web-5d4f8c7b9-abcde",
                "pod.delete",
                &json!({"namespace": "apps", "name": "web-5d4f8c7b9-abcde"}),
            )
            .await
            .unwrap();
        assert_eq!(
            out.message.as_deref(),
            Some("web-5d4f8c7b9-abcde: deleted; its controller starts a new one")
        );
        assert!(out.refresh);
        // Nothing would bring back a pod without controller.
        assert!(
            p.execute(
                "pod/apps/debug",
                "pod.delete",
                &json!({"namespace": "apps", "name": "debug"})
            )
            .await
            .is_err()
        );
    }

    #[tokio::test]
    async fn foreign_names_and_unknown_commands_are_refused() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        for m in ["PATCH", "DELETE", "POST", "PUT"] {
            Mock::given(method(m))
                .respond_with(ResponseTemplate::new(200))
                .expect(0)
                .mount(&server)
                .await;
        }
        let refused = |id: &'static str, cmd: &'static str, args: Value| {
            let p = p.clone();
            async move {
                let e = p.execute(id, cmd, &args).await.unwrap_err();
                assert_eq!(
                    e.kind,
                    scry_core::ProviderErrorKind::InvalidRequest,
                    "{id} {cmd}: {e}"
                );
            }
        };
        // Arguments of another workload or namespace.
        refused(
            "deployment/apps/web",
            "rollout.restart",
            workload_args("deployment", "apps", "api"),
        )
        .await;
        refused(
            "deployment/apps/web",
            "rollout.restart",
            workload_args("deployment", "kube-system", "web"),
        )
        .await;
        refused(
            "deployment/apps/web",
            "rollout.restart",
            workload_args("statefulset", "apps", "web"),
        )
        .await;
        refused("deployment/apps/web", "rollout.restart", json!({})).await;
        // Not in the cluster (or outside the configured namespaces).
        refused(
            "deployment/kube-system/coredns",
            "rollout.restart",
            workload_args("deployment", "kube-system", "coredns"),
        )
        .await;
        refused(
            "pod/apps/gone",
            "pod.delete",
            json!({"namespace": "apps", "name": "gone"}),
        )
        .await;
        // A pod action on a workload and the other way round.
        refused(
            "deployment/apps/web",
            "pod.delete",
            json!({"namespace": "apps", "name": "web"}),
        )
        .await;
        refused(
            "pod/apps/web-5d4f8c7b9-abcde",
            "rollout.restart",
            json!({"kind": "pod", "namespace": "apps", "name": "web-5d4f8c7b9-abcde"}),
        )
        .await;
        refused(
            "pod/apps/web-5d4f8c7b9-abcde",
            "pod.delete",
            json!({"namespace": "apps", "name": "api-7c9d4-xyz12"}),
        )
        .await;
        // Unknown commands.
        refused(
            "deployment/apps/web",
            "delete",
            workload_args("deployment", "apps", "web"),
        )
        .await;
        refused("node/k3s-1", "node.drain", json!({})).await;
    }

    #[tokio::test]
    async fn status_checks_nodes_workloads_and_pods() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        let checks = p.0.poll().await.unwrap();
        let by_id = |id: &str| {
            checks
                .iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("no check {id}"))
        };
        assert_eq!(by_id("node/k3s-1").health, Health::Ok);
        assert_eq!(
            by_id("node/k3s-2").health,
            Health::Down,
            "Unknown is not ready"
        );
        assert_eq!(
            by_id("node/k3s-2").detail.as_deref(),
            Some("not ready: NodeStatusUnknown: Kubelet stopped posting node status.")
        );
        assert_eq!(by_id("node/k3s-3").health, Health::Down);
        let web = by_id("deployment/apps/web");
        assert_eq!(web.health, Health::Degraded);
        assert_eq!(web.title, "apps/web");
        assert_eq!(web.detail.as_deref(), Some("Deployment · 2/3 ready"));
        assert_eq!(by_id("deployment/apps/api").health, Health::Ok);
        assert_eq!(by_id("deployment/apps/broken").health, Health::Down);
        assert_eq!(
            by_id("deployment/apps/idle").health,
            Health::Ok,
            "scaled to 0 on purpose"
        );
        assert_eq!(by_id("statefulset/data/db").health, Health::Ok);
        assert_eq!(
            by_id("daemonset/kube-system/agent").health,
            Health::Degraded
        );
        let crash = by_id("pod/apps/web-5d4f8c7b9-abcde");
        assert_eq!(crash.health, Health::Degraded);
        assert_eq!(crash.detail.as_deref(), Some("Pod · CrashLoopBackOff"));
        assert_eq!(by_id("pod/apps/debug").health, Health::Degraded);
        assert_eq!(
            checks.len(),
            3 + 6 + 4,
            "healthy, young and finished pods and ingresses are no checks"
        );
        // Every poll asks the cluster again.
        let _ = p.0.poll().await.unwrap();
        assert_eq!(server.received_requests().await.unwrap().len(), 12);
    }

    fn pod(phase: &str) -> Pod {
        Pod {
            name: "p".into(),
            namespace: "ns".into(),
            phase: phase.into(),
            reason: None,
            message: None,
            node: None,
            controller: None,
            restarts: 0,
            waiting: None,
            created: Some(now() - chrono::TimeDelta::hours(1)),
            last_termination: None,
        }
    }

    #[test]
    fn pod_problems() {
        let at = now();
        assert_eq!(pod("Running").problem(at), None);
        assert_eq!(pod("Succeeded").problem(at), None);
        for reason in ["CrashLoopBackOff", "ImagePullBackOff", "ErrImagePull"] {
            let p = Pod {
                waiting: Some(reason.into()),
                ..pod("Running")
            };
            assert_eq!(p.problem(at), Some(PodProblem::Waiting(reason.into())));
        }
        let creating = Pod {
            waiting: Some("ContainerCreating".into()),
            created: Some(at - chrono::TimeDelta::minutes(2)),
            ..pod("Pending")
        };
        assert_eq!(creating.problem(at), None, "a young pending pod is fine");
        let stuck = Pod {
            created: Some(at - chrono::TimeDelta::minutes(5)),
            ..creating.clone()
        };
        assert_eq!(stuck.problem(at), Some(PodProblem::Pending(PENDING_GRACE)));
        assert_eq!(
            Pod {
                reason: Some("Evicted".into()),
                ..pod("Failed")
            }
            .problem(at),
            Some(PodProblem::Failed(Some("Evicted".into())))
        );
        let restarts = |n: u32, ago: Option<i64>| Pod {
            restarts: n,
            last_termination: ago.map(|m| at - chrono::TimeDelta::minutes(m)),
            ..pod("Running")
        };
        assert_eq!(
            restarts(5, Some(1)).problem(at),
            None,
            "five are still fine"
        );
        assert_eq!(
            restarts(6, Some(10)).problem(at),
            Some(PodProblem::Restarts(6))
        );
        assert_eq!(restarts(6, None).problem(at), Some(PodProblem::Restarts(6)));
        assert_eq!(
            restarts(40, Some(24 * 60)).problem(at),
            None,
            "stable for a day since the last restart"
        );
    }

    #[test]
    fn texts_and_owners() {
        let ctx = Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german: true,
        };
        assert_eq!(
            PodProblem::Pending(Duration::from_secs(3 * 3600)).text(&ctx),
            "seit 3 h ausstehend"
        );
        assert_eq!(PodProblem::Restarts(7).text(&ctx), "7 Neustarts");
        assert_eq!(PodProblem::Failed(None).text(&ctx), "Fehlgeschlagen");
        let w = |name: &str| Workload {
            kind: WorkloadKind::Deployment,
            name: name.into(),
            namespace: "ns".into(),
            desired: 1,
            current: 1,
            ready: 1,
            available: 1,
            updated: 1,
            images: Vec::new(),
        };
        let owned = |rs: &str| Pod {
            controller: Some(Owner {
                kind: "ReplicaSet".into(),
                name: rs.into(),
            }),
            ..pod("Running")
        };
        let mut pods = vec![
            owned("web-api-7f9c"),
            owned("web-7f9c"),
            owned("other-1a2b"),
        ];
        resolve_owners(&mut pods, &[w("web"), w("web-api")]);
        let owners: Vec<_> = pods
            .iter()
            .map(|p| {
                p.controller
                    .as_ref()
                    .map(|o| format!("{} {}", o.kind, o.name))
                    .unwrap()
            })
            .collect();
        assert_eq!(
            owners,
            [
                "Deployment web-api",
                "Deployment web",
                "ReplicaSet other-1a2b"
            ]
        );
    }

    #[tokio::test]
    async fn missing_fields_and_null_lists_are_tolerated() {
        let (server, p) = setup(false).await;
        for list in [
            "/api/v1/nodes",
            "/apis/apps/v1/deployments",
            "/apis/apps/v1/statefulsets",
            "/apis/apps/v1/daemonsets",
            "/apis/networking.k8s.io/v1/ingresses",
        ] {
            mock_list(&server, list, r#"{"kind":"List","items":null}"#).await;
        }
        mock_list(
            &server,
            "/api/v1/pods",
            r#"{"items":[{"metadata":{"name":"bare"}},{"metadata":{}},{"status":null}]}"#,
        )
        .await;
        assert!(p.search(&q("")).await.unwrap().is_empty());
        let inv = p.0.inventory().await.unwrap();
        assert_eq!(inv.pods.len(), 1, "pods without a name are dropped");
        assert_eq!(inv.pods[0].phase, "Unknown");
    }

    #[tokio::test]
    async fn rejected_tokens_are_reported_without_the_secret() {
        let (server, p) = setup(false).await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(401).set_body_string("invalid bearer token abc-123"),
            )
            .mount(&server)
            .await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(!e.message.contains("abc-123"), "{}", e.message);
        let e = p.0.poll().await.unwrap_err();
        assert!(!e.message.contains("abc-123"), "{}", e.message);
    }

    #[tokio::test]
    async fn requests_keep_a_base_path() {
        // An API server behind a proxy, e.g. `https://rancher.example.internal/k8s/clusters/c-1`.
        let (server, p) = instance(false, "/k8s/clusters/c-1", true, "").await;
        // The first mock that matches answers.
        mock_list(&server, "/k8s/clusters/c-1/api/v1/nodes", NODES).await;
        Mock::given(method("GET"))
            .and(path_regex(r"^/k8s/clusters/c-1/apis?/"))
            .and(header("Authorization", "Bearer abc-123"))
            .respond_with(
                ResponseTemplate::new(200).set_body_raw(r#"{"items":[]}"#, "application/json"),
            )
            .mount(&server)
            .await;
        assert_eq!(p.search(&q("")).await.unwrap().len(), 3);
        assert_eq!(server.received_requests().await.unwrap().len(), 6);
    }

    #[tokio::test]
    async fn a_missing_token_asks_nothing() {
        let (server, p) = instance(false, "", false, "").await;
        let e = p.search(&q("")).await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unauthorized);
        assert!(p.0.poll().await.is_err());
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_slow_api_server_is_reported_as_unavailable() {
        let (server, p) = setup_with(false, "timeout = \"1s\"\n").await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_raw(r#"{"items":[]}"#, "application/json")
                    .set_delay(Duration::from_secs(5)),
            )
            .mount(&server)
            .await;
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable, "{e}");
    }

    #[tokio::test]
    async fn search_keeps_the_last_inventory_while_the_cluster_fails_but_the_status_does_not() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        let before = p.search(&q("")).await.unwrap().len();
        server.reset().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        // Past the time to live: the inventory is fetched again, which fails.
        tokio::time::pause();
        tokio::time::advance(KIND.inventory_ttl * 2).await;
        tokio::time::resume();
        assert_eq!(
            p.search(&q("")).await.unwrap().len(),
            before,
            "the last one"
        );
        assert!(!server.received_requests().await.unwrap().is_empty());
        let e = p.0.poll().await.unwrap_err();
        assert_eq!(e.kind, scry_core::ProviderErrorKind::Unavailable);
    }

    /// Advances the paused clock the cache and the carried parts measure.
    async fn later(d: Duration) {
        tokio::time::pause();
        tokio::time::advance(d).await;
        tokio::time::resume();
    }

    /// A deployment list that keeps failing is carried (its deployments stale in the search)
    /// only until ten cache times after its last real answer (150 s), however often it is
    /// carried; a new pod of a carried deployment shows that deployment, as the owners are
    /// resolved after the carry-over.
    #[tokio::test]
    async fn a_failing_list_is_carried_for_its_time_limit_and_still_owns_new_pods() {
        let (server, p) = setup(false).await;
        mock_cluster(&server).await;
        p.0.poll().await.unwrap();
        server.reset().await;
        mock_list(&server, "/api/v1/nodes", NODES).await;
        mock_list(&server, "/apis/apps/v1/statefulsets", STATEFULSETS).await;
        mock_list(&server, "/apis/apps/v1/daemonsets", DAEMONSETS).await;
        mock_list(&server, "/apis/networking.k8s.io/v1/ingresses", INGRESSES).await;
        Mock::given(method("GET"))
            .and(path("/apis/apps/v1/deployments"))
            .respond_with(ResponseTemplate::new(500).set_body_string("etcd leader changed"))
            .mount(&server)
            .await;
        // A new pod of the ReplicaSet of "web", in a crash loop (so the search lists it).
        mock_list(
            &server,
            "/api/v1/pods",
            r#"{"items":[
                {"metadata":{"name":"web-5d4f8c7b9-new01","namespace":"apps","creationTimestamp":"2026-10-15T11:00:00Z",
                             "ownerReferences":[{"kind":"ReplicaSet","name":"web-5d4f8c7b9","controller":true}]},
                 "status":{"phase":"Running","containerStatuses":[{"name":"web","restartCount":9,"ready":false,
                           "state":{"waiting":{"reason":"CrashLoopBackOff"}}}]}}
            ]}"#,
        )
        .await;
        let stale = |i: &Item| i.badges.iter().any(|b| b.text == "stale");
        for (step, carried) in [(1, true), (2, true), (3, false)] {
            later(Duration::from_secs(60)).await;
            let checks = p.0.poll().await.unwrap();
            assert!(
                checks.iter().any(|c| c.id == "cluster"),
                "{step}: the gap is reported: {checks:#?}"
            );
            let items = p.search(&q("")).await.unwrap();
            let web = items
                .iter()
                .find(|i| i.id.starts_with("deployment/") && i.title == "web");
            let pod = items
                .iter()
                .find(|i| i.title == "web-5d4f8c7b9-new01")
                .unwrap_or_else(|| panic!("{step}: {items:#?}"));
            let owner = pod
                .subtitle
                .as_deref()
                .unwrap_or_default()
                .contains("Deployment web");
            assert!(!stale(pod), "{step}: the pod list is current");
            if carried {
                assert!(web.is_some_and(stale), "{step}: {web:?}");
                assert!(owner, "{step}: {:?}", pod.subtitle);
            } else {
                assert!(web.is_none(), "{step}: past its time limit");
                assert!(!owner, "{step}: {:?}", pod.subtitle);
            }
        }
        // The nodes, read anew each time, are never stale.
        let items = p.search(&q("")).await.unwrap();
        assert!(
            items
                .iter()
                .filter(|i| i.id.starts_with("node/"))
                .all(|i| !stale(i))
        );
    }
}
