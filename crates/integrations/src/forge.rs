//! What Gitea, Forgejo and GitHub have in common: repositories, their workflow runs, and how a
//! repository becomes a result and a check.
//!
//! Both APIs describe a repository with nearly the same fields; the web, clone and run
//! addresses in their answers are taken only when they are http(s) (SSH clone addresses only
//! when they look like one), without user name or password. A repository's workflows are judged
//! by the newest run of each workflow on the default branch that succeeded or failed (runs that
//! were cancelled, skipped or are still running are passed over): one failed workflow makes the
//! repository degraded.

use std::collections::HashMap;
use std::time::Duration;

use chrono::DateTime;
use scry_core::{Action, ActionKind, Badge, Icon, Item, Preview, Risk, Tone};
use scry_status::{Check, Health};
use serde::Deserialize;
use serde_json::Value;
use tokio::time::Instant;
use url::Url;

use crate::common::{self, AnsweredParts, Ctx};

/// Most runs asked for per repository (the newest ones; enough to find every workflow's last
/// decisive run on the default branch in all but busy repositories).
pub const RUNS_PER_REPO: usize = 20;
/// Most failed workflows named in a check.
const MAX_FAILED_NAMED: usize = 3;

// --- The APIs' shapes (only the fields Scry reads; all optional) ---

/// A repository of Gitea, Forgejo or GitHub.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawRepo {
    pub name: Option<String>,
    pub full_name: Option<String>,
    pub owner: Option<RawOwner>,
    pub description: Option<String>,
    pub private: Option<bool>,
    pub fork: Option<bool>,
    pub archived: Option<bool>,
    /// Gitea: a pull mirror.
    pub mirror: Option<bool>,
    /// Gitea: no commit yet.
    pub empty: Option<bool>,
    pub html_url: Option<String>,
    pub clone_url: Option<String>,
    pub ssh_url: Option<String>,
    pub default_branch: Option<String>,
    pub language: Option<String>,
    /// Gitea.
    pub stars_count: Option<u64>,
    /// GitHub.
    pub stargazers_count: Option<u64>,
    pub open_issues_count: Option<u64>,
    pub updated_at: Option<String>,
    /// GitHub: the last push (`updated_at` also changes with stars and settings).
    pub pushed_at: Option<String>,
    /// Gitea: whether the Actions unit is enabled.
    pub has_actions: Option<bool>,
    pub has_issues: Option<bool>,
    /// Gitea.
    pub has_pull_requests: Option<bool>,
    #[serde(deserialize_with = "common::nullable")]
    pub topics: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawOwner {
    pub login: Option<String>,
}

/// A list of runs: GitHub's and Gitea's `actions/runs` and Gitea's `actions/tasks` call it
/// `workflow_runs`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct RawRuns {
    #[serde(alias = "entries", deserialize_with = "common::nullable")]
    pub workflow_runs: Vec<RawRun>,
}

/// One workflow run (GitHub, Gitea 1.24+, Forgejo) or one job of a run (Gitea's
/// `actions/tasks`), with the fields of all of them.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default)]
pub struct RawRun {
    pub id: Value,
    /// GitHub: the workflow's name; Gitea tasks: the job's name.
    pub name: Option<String>,
    pub display_title: Option<String>,
    /// Forgejo.
    pub title: Option<String>,
    /// GitHub: a number; Gitea tasks and Forgejo: the file name ("ci.yml").
    pub workflow_id: Value,
    /// GitHub: ".github/workflows/ci.yml"; Gitea runs: "ci.yml@refs/heads/main".
    pub path: Option<String>,
    pub head_branch: Option<String>,
    /// Forgejo: the branch or tag.
    pub prettyref: Option<String>,
    /// GitHub, Gitea runs: `queued`, `in_progress`, `completed`, …; Gitea tasks and Forgejo:
    /// `success`, `failure`, `running`, `waiting`, …
    pub status: Option<String>,
    /// GitHub, Gitea runs: `success`, `failure`, `cancelled`, `timed_out`, …
    pub conclusion: Option<String>,
    pub html_url: Option<String>,
    pub run_number: Option<i64>,
    /// Forgejo's run number.
    pub index_in_repo: Option<i64>,
}

// --- Repositories ---

/// A repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    /// `owner/name`.
    pub full_name: String,
    pub name: String,
    pub description: Option<String>,
    pub private: bool,
    pub fork: bool,
    pub archived: bool,
    pub mirror: bool,
    pub empty: bool,
    /// The repository's page (http(s) only).
    pub web_url: Option<String>,
    /// Clone address over HTTPS (http(s) only).
    pub clone_https: Option<String>,
    /// Clone address over SSH (`git@host:owner/repo.git` or `ssh://…`).
    pub clone_ssh: Option<String>,
    pub default_branch: Option<String>,
    pub language: Option<String>,
    pub stars: u64,
    pub open_issues: Option<u64>,
    /// The last change (last push on GitHub), seconds since 1970.
    pub changed: Option<i64>,
    /// `Some(false)` when the system says Actions are off for it.
    pub has_actions: Option<bool>,
    pub has_issues: bool,
    pub has_pulls: bool,
    pub topics: Vec<String>,
}

fn text(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn timestamp(s: Option<&str>) -> Option<i64> {
    DateTime::parse_from_rfc3339(s?.trim())
        .ok()
        .map(|t| t.timestamp())
}

impl Repo {
    pub fn from_raw(r: RawRepo) -> Option<Self> {
        let name = text(r.name)?;
        let full_name = text(r.full_name).or_else(|| {
            let owner = text(r.owner.and_then(|o| o.login))?;
            Some(format!("{owner}/{name}"))
        })?;
        if !full_name.contains('/') {
            return None;
        }
        Some(Self {
            changed: timestamp(r.pushed_at.as_deref()).or(timestamp(r.updated_at.as_deref())),
            full_name,
            name,
            description: text(r.description),
            private: r.private.unwrap_or(false),
            fork: r.fork.unwrap_or(false),
            archived: r.archived.unwrap_or(false),
            mirror: r.mirror.unwrap_or(false),
            empty: r.empty.unwrap_or(false),
            web_url: r.html_url.as_deref().and_then(|u| web_address(u, true)),
            clone_https: r.clone_url.as_deref().and_then(|u| web_address(u, false)),
            clone_ssh: r.ssh_url.as_deref().and_then(ssh_address),
            default_branch: text(r.default_branch),
            language: text(r.language),
            stars: r.stars_count.or(r.stargazers_count).unwrap_or(0),
            open_issues: r.open_issues_count,
            has_actions: r.has_actions,
            has_issues: r.has_issues.unwrap_or(true),
            has_pulls: r.has_pull_requests.unwrap_or(true),
            topics: r
                .topics
                .into_iter()
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect(),
        })
    }

    /// `owner` and `name` for the API path.
    pub fn owner_and_name(&self) -> Option<(&str, &str)> {
        self.full_name.split_once('/')
    }

    /// A page below the repository's page (`/actions`, `/issues`).
    fn page(&self, sub: &str) -> Option<String> {
        let base = self.web_url.as_deref()?;
        Some(format!("{}/{sub}", base.trim_end_matches('/')))
    }

    /// Whether the repository may have workflow runs worth checking: not archived, no mirror,
    /// no fork (their workflows are off by default), not empty, Actions not switched off.
    pub fn may_have_runs(&self) -> bool {
        !self.archived
            && !self.mirror
            && !self.fork
            && !self.empty
            && self.has_actions != Some(false)
    }
}

/// An address from an answer as a web address: http(s) only, with a host, without user name
/// and password, query and fragment. `trim` also drops a trailing slash.
pub fn web_address(s: &str, trim: bool) -> Option<String> {
    let mut u = Url::parse(s.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none_or(str::is_empty) {
        return None;
    }
    u.set_username("").ok()?;
    u.set_password(None).ok()?;
    u.set_query(None);
    u.set_fragment(None);
    let mut out = String::from(u);
    if trim && out.ends_with('/') && out.matches('/').count() > 3 {
        out.pop();
    }
    Some(out)
}

/// An SSH clone address: `ssh://[user@]host[:port]/path` or the short `user@host:path`, with
/// nothing that a shell or a terminal would read differently.
pub fn ssh_address(s: &str) -> Option<String> {
    let s = s.trim();
    let safe = |c: char| c.is_ascii_alphanumeric() || "._~@:/-+".contains(c);
    if s.is_empty() || s.len() > 512 || !s.chars().all(safe) || s.starts_with('-') {
        return None;
    }
    if s.starts_with("ssh://") {
        let u = Url::parse(s).ok()?;
        return (u.scheme() == "ssh" && u.host_str().is_some_and(|h| !h.is_empty()))
            .then(|| s.to_owned());
    }
    let (user_host, path) = s.split_once(':')?;
    let (user, host) = user_host.split_once('@')?;
    (!user.is_empty() && !host.is_empty() && !path.is_empty() && !s.contains("://"))
        .then(|| s.to_owned())
}

/// The repositories of an instance (Gitea or GitHub).
#[derive(Debug, Default)]
pub struct Inventory {
    pub repos: Vec<Repo>,
    /// Owners whose repositories could not be read, with the reason.
    pub failed: Vec<(String, String)>,
    /// When the repositories of each owner (in lower case) last answered, and which owners
    /// are taken over.
    pub parts: AnsweredParts,
}

/// The key of an owner in [`Inventory::parts`].
fn owner_key(owner: &str) -> String {
    owner.trim().to_lowercase()
}

impl Inventory {
    /// The repositories of `owner` answered now.
    pub fn answered(&mut self, owner: &str) {
        self.parts.answered(owner_key(owner));
    }

    /// Takes the repositories of the owners that could not be read from `previous`, while
    /// that owner's last real answer is younger than `limit`: an owner that fails once does
    /// not make its repositories, their verdicts and confirmed problems vanish.
    pub fn carry_over(&mut self, previous: &Inventory, limit: Duration) {
        for (owner, _) in &self.failed {
            let key = owner_key(owner);
            if !self.parts.carry(&previous.parts, &key, limit) {
                continue;
            }
            for r in previous.repos.iter().filter(|r| repo_owner(r) == key) {
                if !self.repos.iter().any(|x| x.full_name == r.full_name) {
                    self.repos.push(r.clone());
                }
            }
        }
    }

    /// Whether a repository comes from an owner taken over from an earlier answer.
    pub fn carried(&self, repo: &Repo) -> bool {
        self.parts.is_carried(&repo_owner(repo))
    }
}

/// The owner of a repository, in lower case.
fn repo_owner(repo: &Repo) -> String {
    repo.owner_and_name()
        .map(|(o, _)| owner_key(o))
        .unwrap_or_default()
}

// --- Workflow runs ---

/// How a run (or job) ended, or that it has not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Failure,
    /// Cancelled, skipped, neutral: no verdict about the code.
    Other,
    /// Queued, waiting, running, waiting for approval.
    Pending,
}

impl RawRun {
    pub fn outcome(&self) -> Outcome {
        let c = |s: &Option<String>| s.as_deref().map(str::to_ascii_lowercase);
        match c(&self.conclusion).as_deref() {
            Some("success") => return Outcome::Success,
            Some("failure" | "timed_out" | "startup_failure") => return Outcome::Failure,
            Some("cancelled" | "skipped" | "neutral" | "stale") => return Outcome::Other,
            Some("action_required") => return Outcome::Pending,
            _ => {}
        }
        match c(&self.status).as_deref() {
            Some("success") => Outcome::Success,
            Some("failure") => Outcome::Failure,
            Some("cancelled" | "skipped") => Outcome::Other,
            // `completed` without a conclusion, `unknown`, or something new.
            Some(
                "queued" | "in_progress" | "requested" | "waiting" | "pending" | "running"
                | "blocked",
            ) => Outcome::Pending,
            _ => Outcome::Other,
        }
    }

    /// The workflow it belongs to: its id, else its file, else its name.
    fn workflow(&self) -> String {
        match &self.workflow_id {
            Value::String(s) if !s.trim().is_empty() => return s.trim().to_owned(),
            Value::Number(n) => return n.to_string(),
            _ => {}
        }
        if let Some(p) = self
            .path
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty())
        {
            return p.split('@').next().unwrap_or(p).to_owned();
        }
        self.name.clone().unwrap_or_default()
    }

    /// A name for the workflow in texts: the file without folder and extension, else the name.
    fn workflow_label(&self) -> String {
        let file = match &self.workflow_id {
            Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_owned()),
            _ => self
                .path
                .as_deref()
                .map(|p| p.split('@').next().unwrap_or(p).to_owned()),
        };
        // GitHub names the workflow itself; Gitea's tasks name the job, the file is better.
        if self.workflow_id.is_number()
            && let Some(n) = common::present(self.name.as_deref())
        {
            return n.to_owned();
        }
        match file {
            Some(f) => {
                let base = f.rsplit('/').next().unwrap_or(&f);
                base.strip_suffix(".yml")
                    .or_else(|| base.strip_suffix(".yaml"))
                    .unwrap_or(base)
                    .to_owned()
            }
            None => self.name.clone().unwrap_or_else(|| "workflow".to_owned()),
        }
    }

    fn branch(&self) -> Option<&str> {
        let b = common::present(self.head_branch.as_deref())
            .or(common::present(self.prettyref.as_deref()))?;
        Some(b.strip_prefix("refs/heads/").unwrap_or(b))
    }

    fn number(&self) -> Option<i64> {
        self.run_number.or(self.index_in_repo)
    }

    /// The run's key within its workflow: its number, else its id.
    fn run_key(&self) -> String {
        match self.number() {
            Some(n) => n.to_string(),
            None => self.id.to_string(),
        }
    }

    /// Newest first: by number, else by id.
    fn order(&self) -> i64 {
        self.number().or(self.id.as_i64()).unwrap_or(0)
    }
}

/// A workflow whose newest decisive run failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedRun {
    pub workflow: String,
    pub number: Option<i64>,
    pub title: Option<String>,
    /// The run's page (http(s) only).
    pub url: Option<String>,
}

/// What the newest runs of a repository's workflows say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub failed: Vec<FailedRun>,
    /// Workflows whose newest decisive run succeeded.
    pub passing: usize,
    /// A run is queued or running.
    pub running: bool,
}

impl Verdict {
    /// Judges the runs of a repository on its default branch (all runs when either is unknown).
    /// `None` when no workflow has a run that succeeded or failed.
    pub fn of(runs: &[RawRun], default_branch: Option<&str>) -> Option<Self> {
        let on_branch: Vec<&RawRun> = runs
            .iter()
            .filter(|r| match (default_branch, r.branch()) {
                (Some(d), Some(b)) => d == b,
                _ => true,
            })
            .collect();
        let running = on_branch.iter().any(|r| r.outcome() == Outcome::Pending);
        // Workflow → run → its jobs (one entry per run, except for Gitea's tasks).
        let mut workflows: HashMap<String, HashMap<String, Vec<&RawRun>>> = HashMap::new();
        for r in &on_branch {
            workflows
                .entry(r.workflow())
                .or_default()
                .entry(r.run_key())
                .or_default()
                .push(r);
        }
        let mut failed = Vec::new();
        let mut passing = 0;
        let mut names: Vec<&String> = workflows.keys().collect();
        names.sort();
        for name in names {
            let mut runs: Vec<&Vec<&RawRun>> = workflows[name].values().collect();
            runs.sort_by_key(|jobs| std::cmp::Reverse(jobs.iter().map(|j| j.order()).max()));
            // The newest run that is over and says something about the code.
            let decisive = runs.into_iter().find_map(|jobs| {
                let outcomes: Vec<Outcome> = jobs.iter().map(|j| j.outcome()).collect();
                if outcomes.contains(&Outcome::Failure) {
                    Some((Outcome::Failure, jobs))
                } else if outcomes.contains(&Outcome::Pending) {
                    None
                } else if outcomes.contains(&Outcome::Success) {
                    Some((Outcome::Success, jobs))
                } else {
                    None
                }
            });
            match decisive {
                Some((Outcome::Failure, jobs)) => {
                    let first = jobs[0];
                    failed.push(FailedRun {
                        workflow: first.workflow_label(),
                        number: first.number(),
                        title: text(first.display_title.clone()).or(text(first.title.clone())),
                        url: jobs
                            .iter()
                            .find_map(|j| j.html_url.as_deref().and_then(|u| web_address(u, true))),
                    });
                }
                Some(_) => passing += 1,
                None => {}
            }
        }
        (passing > 0 || !failed.is_empty()).then_some(Self {
            failed,
            passing,
            running,
        })
    }

    pub fn health(&self) -> Health {
        if self.failed.is_empty() {
            Health::Ok
        } else {
            Health::Degraded
        }
    }

    /// "ci failed (#42), deploy failed" / "3 workflows ok".
    pub fn summary(&self, ctx: &Ctx) -> String {
        if self.failed.is_empty() {
            return match (self.passing, ctx.german) {
                (1, true) => "1 Workflow ok".to_owned(),
                (n, true) => format!("{n} Workflows ok"),
                (1, false) => "1 workflow ok".to_owned(),
                (n, false) => format!("{n} workflows ok"),
            };
        }
        let mut parts: Vec<String> = self
            .failed
            .iter()
            .take(MAX_FAILED_NAMED)
            .map(|f| {
                let what = ctx.tr("fehlgeschlagen", "failed");
                match f.number {
                    Some(n) => format!("{} {what} (#{n})", f.workflow),
                    None => format!("{} {what}", f.workflow),
                }
            })
            .collect();
        if self.failed.len() > MAX_FAILED_NAMED {
            parts.push(format!("+{}", self.failed.len() - MAX_FAILED_NAMED));
        }
        parts.join(", ")
    }
}

/// The repositories whose runs the status asks for: those that may have runs, the most
/// recently changed first, at most `max`.
pub fn run_candidates(repos: &[Repo], max: usize) -> Vec<&Repo> {
    let mut list: Vec<&Repo> = repos.iter().filter(|r| r.may_have_runs()).collect();
    list.sort_by_key(|r| std::cmp::Reverse(r.changed.unwrap_or(0)));
    list.truncate(max);
    list
}

/// How long a repository without any run is left alone before its runs are asked for again.
pub const IDLE_RECHECK: Duration = Duration::from_secs(3600);

/// What the status polls learnt about the runs of an instance's repositories: verdicts for the
/// search, the last checks, and repositories without runs (asked again after
/// [`IDLE_RECHECK`]).
#[derive(Debug, Default)]
pub struct RunMemory {
    verdicts: HashMap<String, Verdict>,
    checks: HashMap<String, Check>,
    /// When the runs of a repository last gave a verdict.
    answered: HashMap<String, Instant>,
    idle: HashMap<String, Instant>,
}

impl RunMemory {
    /// The repositories to ask now: [`run_candidates`] without the idle ones, at most `max`.
    pub fn candidates<'a>(&mut self, repos: &'a [Repo], max: usize, now: Instant) -> Vec<&'a Repo> {
        self.idle.retain(|_, until| *until > now);
        let list: Vec<&Repo> = run_candidates(repos, usize::MAX)
            .into_iter()
            .filter(|r| !self.idle.contains_key(&r.full_name))
            .take(max)
            .collect();
        // Repositories that dropped out keep no verdict: the search would show an old one.
        self.verdicts
            .retain(|name, _| list.iter().any(|r| &r.full_name == name));
        self.checks
            .retain(|name, _| list.iter().any(|r| &r.full_name == name));
        self.answered
            .retain(|name, _| list.iter().any(|r| &r.full_name == name));
        list
    }

    /// Records the runs of a repository (`None`: it has no Actions) and returns its check, if
    /// a workflow has a decisive run.
    pub fn record(
        &mut self,
        repo: &Repo,
        runs: Option<&[RawRun]>,
        now: Instant,
        ctx: &Ctx,
    ) -> Option<Check> {
        let key = repo.full_name.clone();
        let runs = runs.unwrap_or_default();
        match Verdict::of(runs, repo.default_branch.as_deref()) {
            Some(v) => {
                let c = check(repo, &v, ctx);
                self.verdicts.insert(key.clone(), v);
                self.checks.insert(key.clone(), c.clone());
                self.answered.insert(key, now);
                Some(c)
            }
            None => {
                if runs.is_empty() {
                    self.idle.insert(key.clone(), now + IDLE_RECHECK);
                }
                self.verdicts.remove(&key);
                self.checks.remove(&key);
                self.answered.remove(&key);
                None
            }
        }
    }

    /// The check of a repository whose runs could not be read: the last verdict's check while
    /// it is younger than `keep` (so a confirmed failure does not vanish with one failed
    /// request), else unknown.
    pub fn unreadable(&mut self, repo: &Repo, error: &str, ctx: &Ctx, keep: Duration) -> Check {
        let key = &repo.full_name;
        let fresh = self.answered.get(key).is_some_and(|at| at.elapsed() < keep);
        if fresh && let Some(last) = self.checks.get(key) {
            let mut c = last.clone();
            let note = format!(
                "{}: {error}",
                ctx.tr("jetzt nicht lesbar", "not readable now")
            );
            c.detail = Some(match c.detail.take() {
                Some(d) => format!("{d} ({note})"),
                None => note,
            });
            return c;
        }
        self.answered.remove(key);
        self.verdicts.remove(key);
        let c = Check::new(
            format!("repo/{}", repo.full_name),
            repo.full_name.clone(),
            Health::Unknown,
        )
        .detail(format!(
            "{}: {error}",
            ctx.tr("Workflows nicht lesbar", "workflows not readable")
        ));
        self.checks.insert(repo.full_name.clone(), c.clone());
        c
    }

    pub fn verdict(&self, full_name: &str) -> Option<&Verdict> {
        self.verdicts.get(full_name)
    }

    /// The checks of the last polls, by repository.
    pub fn last_checks(&self) -> Vec<Check> {
        let mut out: Vec<Check> = self.checks.values().cloned().collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }
}

/// The check of a repository's workflows.
pub fn check(repo: &Repo, verdict: &Verdict, ctx: &Ctx) -> Check {
    let mut check = Check::new(
        format!("repo/{}", repo.full_name),
        repo.full_name.clone(),
        verdict.health(),
    )
    .detail(verdict.summary(ctx));
    let url = verdict
        .failed
        .iter()
        .find_map(|f| f.url.clone())
        .or_else(|| repo.page("actions"));
    if let Some(u) = url {
        check = check.url(u);
    }
    check
}

/// The texts of a system that differ in results.
#[derive(Debug, Clone, Copy)]
pub struct System {
    /// "Gitea", "GitHub".
    pub name: &'static str,
    pub icon: &'static str,
}

/// A repository as a result: opens its page (and its Actions, issues and pull requests),
/// copies its clone addresses and name. `verdict` is what the last status poll found.
pub fn item(repo: &Repo, ctx: &Ctx, system: System, verdict: Option<&Verdict>) -> Item {
    let mut item = Item::new(format!("repo/{}", repo.full_name), repo.full_name.clone())
        .icon(Icon::Builtin(system.icon.to_owned()));
    let mut parts: Vec<String> = Vec::new();
    if let Some(d) = &repo.description {
        parts.push(scry_common::redact::truncate(d, 120));
    }
    if let Some(l) = &repo.language {
        parts.push(l.clone());
    }
    if repo.stars > 0 {
        parts.push(format!("★ {}", repo.stars));
    }
    if !parts.is_empty() {
        item = item.subtitle(parts.join(" · "));
    }
    let flags = [
        (repo.private, ctx.tr("privat", "private"), Tone::Neutral),
        (
            repo.archived,
            ctx.tr("archiviert", "archived"),
            Tone::Warning,
        ),
        (repo.fork, "Fork", Tone::Neutral),
        (repo.mirror, ctx.tr("Spiegel", "mirror"), Tone::Neutral),
    ];
    for (on, label, tone) in flags {
        if on {
            item = item.badge(Badge::new(label, tone));
        }
    }
    if let Some(v) = verdict {
        if !v.failed.is_empty() {
            item = item.badge(Badge::new(
                ctx.tr("Workflow fehlgeschlagen", "workflow failed"),
                Tone::Error,
            ));
        } else if v.running {
            item = item.badge(Badge::new(
                ctx.tr("Workflow läuft", "workflow running"),
                Tone::Info,
            ));
        }
    }
    if let Some(url) = &repo.web_url {
        let title = if ctx.german {
            format!("In {} öffnen", system.name)
        } else {
            format!("Open in {}", system.name)
        };
        item = item.action(Action::new(
            "open",
            title,
            Risk::Safe,
            ActionKind::Open {
                target: url.clone(),
            },
        ));
    }
    let pages = [
        (
            "open-actions",
            ctx.tr("Actions öffnen", "Open Actions"),
            "actions",
            repo.has_actions != Some(false) && !repo.mirror,
        ),
        (
            "open-issues",
            ctx.tr("Issues öffnen", "Open issues"),
            "issues",
            repo.has_issues,
        ),
        (
            "open-pulls",
            ctx.tr("Pull-Requests öffnen", "Open pull requests"),
            "pulls",
            repo.has_pulls,
        ),
    ];
    for (id, title, sub, shown) in pages {
        if shown && let Some(target) = repo.page(sub) {
            item = item.action(Action::new(
                id,
                title,
                Risk::Safe,
                ActionKind::Open { target },
            ));
        }
    }
    if let Some(c) = &repo.clone_https {
        item = item.action(Action::copy(
            "copy-clone",
            ctx.tr("Clone-Adresse kopieren (HTTPS)", "Copy clone URL (HTTPS)"),
            c.clone(),
        ));
    }
    if let Some(c) = &repo.clone_ssh {
        item = item.action(Action::copy(
            "copy-ssh",
            ctx.tr("Clone-Adresse kopieren (SSH)", "Copy clone URL (SSH)"),
            c.clone(),
        ));
    }
    item = item.action(Action::copy(
        "copy-name",
        ctx.tr("Namen kopieren", "Copy name"),
        repo.full_name.clone(),
    ));
    if let Some((owner, _)) = repo.owner_and_name() {
        item = item.keyword(owner.to_owned());
    }
    item = item.keyword(repo.name.clone());
    for t in &repo.topics {
        item = item.keyword(t.clone());
    }
    if let Some(l) = &repo.language {
        item = item.keyword(l.clone());
    }

    let mut rows = vec![("Repository".to_owned(), repo.full_name.clone())];
    let mut row = |key: &str, value: Option<String>| {
        if let Some(v) = value {
            rows.push((key.to_owned(), v));
        }
    };
    row(
        ctx.tr("Beschreibung", "Description"),
        repo.description.clone(),
    );
    row(
        ctx.tr("Standard-Branch", "Default branch"),
        repo.default_branch.clone(),
    );
    row(ctx.tr("Sprache", "Language"), repo.language.clone());
    let visibility = if repo.private {
        ctx.tr("privat", "private")
    } else {
        ctx.tr("öffentlich", "public")
    };
    row(
        ctx.tr("Sichtbarkeit", "Visibility"),
        Some(visibility.to_owned()),
    );
    row(ctx.tr("Sterne", "Stars"), Some(repo.stars.to_string()));
    row(
        ctx.tr("Offene Issues", "Open issues"),
        repo.open_issues.map(|n| n.to_string()),
    );
    row(
        ctx.tr("Letzte Änderung", "Last change"),
        repo.changed
            .and_then(|t| DateTime::from_timestamp(t, 0))
            .map(|t| t.format("%Y-%m-%d %H:%M UTC").to_string()),
    );
    row("Workflows", verdict.map(|v| v.summary(ctx)));
    row("Clone (HTTPS)", repo.clone_https.clone());
    row("Clone (SSH)", repo.clone_ssh.clone());
    item.preview(Preview::Table(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use scry_secrets::{MemoryStore, Secrets};
    use std::sync::Arc;

    fn ctx(german: bool) -> Ctx {
        Ctx {
            secrets: Secrets::new(Arc::new(MemoryStore::default()), None),
            german,
        }
    }

    fn run(json: &str) -> RawRun {
        serde_json::from_str(json).unwrap()
    }

    fn repo(full_name: &str) -> Repo {
        let (owner, name) = full_name.split_once('/').unwrap();
        Repo::from_raw(RawRepo {
            name: Some(name.into()),
            full_name: Some(full_name.into()),
            owner: Some(RawOwner {
                login: Some(owner.into()),
            }),
            default_branch: Some("main".into()),
            ..RawRepo::default()
        })
        .unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn an_owner_that_fails_keeps_its_repositories_until_they_are_too_old() {
        let limit = Duration::from_secs(1200);
        let mut first = Inventory {
            repos: vec![repo("tobias/a"), repo("HomeLab/apps")],
            ..Inventory::default()
        };
        first.answered("tobias");
        first.answered("homelab");
        // `homelab` fails: its repository is taken over, `tobias` is current.
        tokio::time::advance(Duration::from_secs(600)).await;
        let mut second = Inventory {
            repos: vec![repo("tobias/a")],
            failed: vec![("homelab".into(), "HTTP 500".into())],
            ..Inventory::default()
        };
        second.answered("tobias");
        second.carry_over(&first, limit);
        let names: Vec<&str> = second.repos.iter().map(|r| r.full_name.as_str()).collect();
        assert_eq!(names, ["tobias/a", "HomeLab/apps"]);
        assert!(second.carried(&second.repos[1]));
        assert!(!second.carried(&second.repos[0]));
        // Taking it over again does not make it younger.
        tokio::time::advance(Duration::from_secs(600)).await;
        let mut third = Inventory {
            failed: vec![("homelab".into(), "HTTP 500".into())],
            ..Inventory::default()
        };
        third.carry_over(&second, limit);
        assert!(third.repos.is_empty(), "1200 s after its last answer");
    }

    #[tokio::test(start_paused = true)]
    async fn a_repository_whose_runs_fail_keeps_its_last_check_for_a_while() {
        let ctx = ctx(false);
        let keep = Duration::from_secs(300);
        let r = repo("tobias/a");
        let mut memory = RunMemory::default();
        let runs = [run(
            r#"{"id":1,"name":"ci","workflow_id":7,"head_branch":"main","status":"completed","conclusion":"failure","run_number":3}"#,
        )];
        let c = memory
            .record(&r, Some(&runs), Instant::now(), &ctx)
            .unwrap();
        assert_eq!(c.health, Health::Degraded);
        tokio::time::advance(Duration::from_secs(60)).await;
        let kept = memory.unreadable(&r, "timeout", &ctx, keep);
        assert_eq!(kept.health, Health::Degraded, "the confirmed failure stays");
        assert!(kept.detail.unwrap().contains("not readable now: timeout"));
        assert!(memory.verdict("tobias/a").is_some());
        tokio::time::advance(keep).await;
        let gone = memory.unreadable(&r, "timeout", &ctx, keep);
        assert_eq!(gone.health, Health::Unknown, "too old by now");
        assert!(memory.verdict("tobias/a").is_none());
    }

    #[test]
    fn addresses_from_answers_are_checked() {
        assert_eq!(
            web_address("https://user:pw@git.example.internal/org/repo/?x=1#y", true),
            Some("https://git.example.internal/org/repo".to_owned())
        );
        assert_eq!(
            web_address("https://git.example.internal/org/repo.git", false),
            Some("https://git.example.internal/org/repo.git".to_owned())
        );
        assert_eq!(
            web_address("https://git.example.internal/", true),
            Some("https://git.example.internal/".to_owned()),
            "the root keeps its slash"
        );
        for bad in [
            "javascript:alert(1)",
            "file:///C:/x",
            "ssh://git@h/x",
            "/org/repo",
            "",
        ] {
            assert_eq!(web_address(bad, true), None, "{bad}");
        }
        assert_eq!(
            ssh_address("git@git.example.internal:org/repo.git").as_deref(),
            Some("git@git.example.internal:org/repo.git")
        );
        assert_eq!(
            ssh_address("ssh://git@git.example.internal:2222/org/repo.git").as_deref(),
            Some("ssh://git@git.example.internal:2222/org/repo.git")
        );
        for bad in [
            "git@h:org/repo.git; rm -rf ~",
            "-oProxyCommand=x@h:y",
            "https://h/org/repo.git",
            "git@h:",
            "h:org/repo",
            "git@h:org\n/repo",
        ] {
            assert_eq!(ssh_address(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn repositories_read_both_shapes() {
        let gitea: RawRepo = serde_json::from_str(
            r#"{"id":1,"name":"apps","full_name":"homelab/apps","owner":{"login":"homelab"},
                "description":" Deployments ","private":true,"fork":false,"archived":false,"mirror":false,
                "empty":false,"html_url":"https://git.example.internal/homelab/apps",
                "clone_url":"https://git.example.internal/homelab/apps.git",
                "ssh_url":"git@git.example.internal:homelab/apps.git","default_branch":"main",
                "stars_count":3,"open_issues_count":2,"updated_at":"2026-10-01T12:00:00+02:00",
                "has_actions":true,"has_issues":true,"has_pull_requests":false,"topics":null}"#,
        )
        .unwrap();
        let r = Repo::from_raw(gitea).unwrap();
        assert_eq!(r.full_name, "homelab/apps");
        assert_eq!(r.description.as_deref(), Some("Deployments"));
        assert_eq!(r.stars, 3);
        assert_eq!(r.changed, Some(1_790_848_800));
        assert!(!r.has_pulls);
        assert!(r.may_have_runs());
        let github: RawRepo = serde_json::from_str(
            r#"{"name":"scry","owner":{"login":"example-org"},"description":null,"private":false,
                "html_url":"https://github.example.internal/example-org/scry","stargazers_count":7,
                "pushed_at":"2026-10-02T00:00:00Z","updated_at":"2020-01-01T00:00:00Z","fork":true,
                "topics":["rust","launcher"],"language":"Rust"}"#,
        )
        .unwrap();
        let r = Repo::from_raw(github).unwrap();
        assert_eq!(r.full_name, "example-org/scry", "from owner and name");
        assert_eq!(r.stars, 7);
        assert_eq!(r.changed, Some(1_790_899_200), "the last push");
        assert!(!r.may_have_runs(), "a fork");
        assert!(Repo::from_raw(RawRepo::default()).is_none());
        let unsafe_links: RawRepo = serde_json::from_str(
            r#"{"name":"x","full_name":"o/x","html_url":"javascript:alert(1)","clone_url":"file:///C:/x",
                "ssh_url":"git@h:o/x.git && calc"}"#,
        )
        .unwrap();
        let r = Repo::from_raw(unsafe_links).unwrap();
        assert_eq!((r.web_url, r.clone_https, r.clone_ssh), (None, None, None));
    }

    #[test]
    fn the_newest_decisive_run_of_each_workflow_counts() {
        let runs: Vec<RawRun> = [
            // GitHub's shape, newest first.
            r#"{"id":105,"name":"CI","workflow_id":11,"head_branch":"main","status":"in_progress","conclusion":null,"run_number":45}"#,
            r#"{"id":104,"name":"CI","workflow_id":11,"head_branch":"main","status":"completed","conclusion":"cancelled","run_number":44}"#,
            r#"{"id":103,"name":"CI","workflow_id":11,"head_branch":"main","status":"completed","conclusion":"failure","run_number":43,"html_url":"https://github.example.internal/o/r/actions/runs/103","display_title":"Bump deps"}"#,
            r#"{"id":102,"name":"CI","workflow_id":11,"head_branch":"main","status":"completed","conclusion":"success","run_number":42}"#,
            r#"{"id":101,"name":"Release","workflow_id":12,"head_branch":"main","status":"completed","conclusion":"success","run_number":7}"#,
            // Another branch does not count.
            r#"{"id":106,"name":"Release","workflow_id":12,"head_branch":"feature","status":"completed","conclusion":"failure","run_number":8}"#,
        ]
        .iter()
        .map(|j| run(j))
        .collect();
        let v = Verdict::of(&runs, Some("main")).unwrap();
        assert_eq!(v.passing, 1);
        assert!(v.running);
        assert_eq!(
            v.failed,
            [FailedRun {
                workflow: "CI".into(),
                number: Some(43),
                title: Some("Bump deps".into()),
                url: Some("https://github.example.internal/o/r/actions/runs/103".into()),
            }]
        );
        assert_eq!(v.health(), Health::Degraded);
        assert_eq!(v.summary(&ctx(false)), "CI failed (#43)");
        assert_eq!(v.summary(&ctx(true)), "CI fehlgeschlagen (#43)");
        // A fixed workflow is ok again.
        let fixed = [run(
            r#"{"id":107,"name":"CI","workflow_id":11,"head_branch":"main","status":"completed","conclusion":"success","run_number":46}"#,
        )];
        let all: Vec<RawRun> = fixed.iter().cloned().chain(runs).collect();
        let v = Verdict::of(&all, Some("main")).unwrap();
        assert!(v.failed.is_empty());
        assert_eq!(v.summary(&ctx(false)), "2 workflows ok");
        assert_eq!(v.health(), Health::Ok);
        // Nothing decisive: no verdict.
        assert_eq!(Verdict::of(&all[1..2], Some("main")), None);
        assert_eq!(Verdict::of(&[], None), None);
    }

    #[test]
    fn gitea_tasks_are_jobs_of_runs() {
        // Gitea 1.22's `actions/tasks`: one entry per job; a failed job fails its run.
        let runs: Vec<RawRun> = [
            r#"{"id":9,"name":"lint","workflow_id":"ci.yml","head_branch":"main","status":"success","run_number":5}"#,
            r#"{"id":8,"name":"test","workflow_id":"ci.yml","head_branch":"main","status":"failure","run_number":5}"#,
            r#"{"id":7,"name":"test","workflow_id":"ci.yml","head_branch":"main","status":"success","run_number":4}"#,
            r#"{"id":6,"name":"build","workflow_id":"docker.yaml","head_branch":"main","status":"running","run_number":3}"#,
            r#"{"id":5,"name":"build","workflow_id":"docker.yaml","head_branch":"main","status":"success","run_number":2}"#,
        ]
        .iter()
        .map(|j| run(j))
        .collect();
        let v = Verdict::of(&runs, Some("main")).unwrap();
        assert_eq!(v.failed.len(), 1);
        assert_eq!(v.failed[0].workflow, "ci");
        assert_eq!(v.failed[0].number, Some(5));
        assert_eq!(v.passing, 1, "docker: the run before the running one");
        // Forgejo's runs: title, prettyref, index_in_repo.
        let forgejo = [run(
            r#"{"id":3,"title":"Fix","workflow_id":"build.yml","prettyref":"main","status":"failure","index_in_repo":12,"html_url":"https://git.example.internal/o/r/actions/runs/12"}"#,
        )];
        let v = Verdict::of(&forgejo, Some("main")).unwrap();
        assert_eq!(v.summary(&ctx(false)), "build failed (#12)");
        assert_eq!(v.failed[0].title.as_deref(), Some("Fix"));
        // Gitea 1.24's runs: the file in `path`, a conclusion.
        let gitea = [run(
            r#"{"id":4,"path":"deploy.yml@refs/heads/main","head_branch":"main","status":"completed","conclusion":"failure","run_number":3}"#,
        )];
        assert_eq!(
            Verdict::of(&gitea, Some("main"))
                .unwrap()
                .summary(&ctx(false)),
            "deploy failed (#3)"
        );
    }

    #[test]
    fn candidates_are_the_most_recently_changed() {
        let repo = |name: &str, changed: i64, archived: bool| Repo {
            full_name: format!("o/{name}"),
            name: name.into(),
            description: None,
            private: false,
            fork: false,
            archived,
            mirror: false,
            empty: false,
            web_url: Some(format!("https://git.example.internal/o/{name}")),
            clone_https: None,
            clone_ssh: None,
            default_branch: Some("main".into()),
            language: None,
            stars: 0,
            open_issues: None,
            changed: Some(changed),
            has_actions: None,
            has_issues: true,
            has_pulls: true,
            topics: Vec::new(),
        };
        let repos = [
            repo("a", 1, false),
            repo("b", 3, false),
            repo("c", 5, true),
            repo("d", 2, false),
        ];
        let names: Vec<&str> = run_candidates(&repos, 2)
            .into_iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(names, ["b", "d"]);
        let v = Verdict {
            failed: Vec::new(),
            passing: 1,
            running: false,
        };
        let c = check(&repos[1], &v, &ctx(false));
        assert_eq!(c.id, "repo/o/b");
        assert_eq!(c.health, Health::Ok);
        assert_eq!(c.detail.as_deref(), Some("1 workflow ok"));
        assert_eq!(
            c.url.as_deref(),
            Some("https://git.example.internal/o/b/actions")
        );
    }
}
