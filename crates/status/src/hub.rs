//! Polling, confirmation of changes, history and publication.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::{Mutex, RwLock};
use tokio::runtime::Handle;
use tokio::sync::{Notify, watch};
// Tokio's clock, so paused time in tests also governs the refresh gap.
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::model::{
    Check, CheckStatus, Health, SourceStatus, StatusSnapshot, StatusSource, Transition,
};

/// Shortest interval a source may ask for.
pub const MIN_INTERVAL: Duration = Duration::from_secs(10);
/// Longest time one poll may take, unless the source says otherwise
/// ([`StatusSource::poll_timeout`]): a safety net above the timeouts and retries of the
/// sources' own requests (up to 120 s, three tries).
pub const POLL_TIMEOUT: Duration = Duration::from_secs(6 * 60);
/// Consecutive bad observations before a change to worse (or a failure) is reported. A change
/// to better is reported at once.
const CONFIRM: u32 = 2;
/// Transitions kept per check.
const HISTORY: usize = 20;
/// "Refresh now" is ignored for a source polled this recently.
const REFRESH_GAP: Duration = Duration::from_secs(5);

fn unix(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[derive(Debug, Clone)]
struct Tracked {
    check: Check,
    since: SystemTime,
    /// A worse health seen in a row, not confirmed yet: the better of the bad states seen
    /// during the streak, and how many polls the streak is long.
    pending: Option<(Health, u32)>,
    history: VecDeque<Transition>,
    /// A check that appeared with a problem and is not confirmed yet: not shown.
    hidden: bool,
}

#[derive(Debug, Clone)]
struct SourceState {
    name: String,
    checks: Vec<Tracked>,
    failures: u32,
    error: Option<String>,
    last_success: Option<SystemTime>,
    last_poll: Option<Instant>,
    /// A poll is running: "refresh now" would only start another one right after it.
    polling: bool,
}

impl SourceState {
    fn new(name: String) -> Self {
        Self {
            name,
            checks: Vec::new(),
            failures: 0,
            error: None,
            last_success: None,
            last_poll: None,
            polling: false,
        }
    }

    /// Merges the result of a successful poll.
    fn observe(&mut self, observed: Vec<Check>, now: SystemTime) {
        // On the first answer everything counts as it is; after that a check the system did not
        // report before was ok then (many systems report a container or pod only while it has a
        // problem), so a new bad check needs confirming like any other change to worse.
        let first = self.last_success.is_none();
        self.failures = 0;
        self.error = None;
        self.last_success = Some(now);
        let mut next = Vec::with_capacity(observed.len());
        for check in observed {
            let Some(mut t) = self
                .checks
                .iter()
                .position(|t| t.check.id == check.id)
                .map(|i| self.checks.swap_remove(i))
            else {
                let bad = check.health >= Health::Degraded;
                if first || !bad {
                    next.push(Tracked {
                        check,
                        since: now,
                        pending: None,
                        history: VecDeque::new(),
                        hidden: false,
                    });
                } else {
                    let seen = check.health;
                    next.push(Tracked {
                        check: Check {
                            health: Health::Ok,
                            ..check
                        },
                        since: now,
                        pending: Some((seen, 1)),
                        history: VecDeque::new(),
                        hidden: true,
                    });
                }
                continue;
            };
            let confirmed = t.check.health;
            let seen = check.health;
            let accepted = if seen == confirmed {
                t.pending = None;
                t.hidden = false;
                None
            } else if seen < confirmed {
                // Better: at once.
                Some(seen)
            } else {
                // Worse: counted over the whole streak, even if the bad state changes on the
                // way (0/2 and 1/2 ready); confirmed is the better of the bad states seen.
                let (least, count) = match t.pending {
                    Some((h, n)) => (h.min(seen), n + 1),
                    None => (seen, 1),
                };
                t.pending = Some((least, count));
                (count >= CONFIRM).then_some(least)
            };
            match accepted {
                Some(health) => {
                    t.history.push_front(Transition {
                        at: unix(now),
                        from: confirmed,
                        to: health,
                    });
                    t.history.truncate(HISTORY);
                    t.since = now;
                    t.pending = None;
                    t.hidden = false;
                    t.check = Check { health, ..check };
                }
                // Same health: the rest (detail, title, link) is taken at once.
                None if t.pending.is_none() => t.check = check,
                // A change to worse that is not confirmed yet: what is shown stays as it was,
                // detail included, so the state and its explanation fit together.
                None => {}
            }
            next.push(t);
        }
        // Checks the system no longer reports are gone (a deleted VM, a container that came
        // back).
        self.checks = next;
    }

    fn fail(&mut self, message: String) {
        self.failures += 1;
        if self.failures >= CONFIRM {
            self.error = Some(message);
        }
    }

    fn status(&self, id: &str) -> SourceStatus {
        let health = if self.error.is_some() {
            Health::Down
        } else if self.last_success.is_none() {
            // Nothing is known yet (no answer, or a first failure that is not confirmed).
            Health::Unknown
        } else {
            self.checks
                .iter()
                .filter(|t| !t.hidden)
                .map(|t| t.check.health)
                .fold(Health::Ok, Health::worst)
        };
        let mut checks: Vec<CheckStatus> = self
            .checks
            .iter()
            .filter(|t| !t.hidden)
            .map(|t| CheckStatus {
                id: t.check.id.clone(),
                title: t.check.title.clone(),
                health: t.check.health,
                detail: t.check.detail.clone(),
                url: t.check.url.clone(),
                since: unix(t.since),
                history: t.history.iter().cloned().collect(),
            })
            .collect();
        // Worst first, then by title.
        checks.sort_by(|a, b| b.health.cmp(&a.health).then_with(|| a.title.cmp(&b.title)));
        SourceStatus {
            id: id.to_owned(),
            name: self.name.clone(),
            health,
            error: self.error.clone(),
            checks,
            last_success: self.last_success.map(unix),
        }
    }
}

struct Running {
    id: String,
    cancel: CancellationToken,
    poll_now: Arc<Notify>,
}

struct Inner {
    runtime: Handle,
    running: Mutex<Vec<Running>>,
    states: RwLock<BTreeMap<String, SourceState>>,
    tx: watch::Sender<Arc<StatusSnapshot>>,
}

impl Inner {
    fn publish(&self) {
        let states = self.states.read();
        let sources = states.iter().map(|(id, s)| s.status(id)).collect();
        let snapshot = Arc::new(StatusSnapshot::from_sources(sources));
        self.tx.send_if_modified(|current| {
            if **current == *snapshot {
                false
            } else {
                *current = snapshot;
                true
            }
        });
    }
}

/// Polls the status sources and publishes their state.
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hub")
            .field("sources", &self.inner.running.lock().len())
            .finish_non_exhaustive()
    }
}

/// Spreads the polls of many sources: the first one after up to two seconds, then the interval
/// ±10 %, derived from the source id so restarts do not line up either.
fn jitter(id: &str, round: u64, base: Duration) -> Duration {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.bytes().chain(round.to_le_bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    #[allow(clippy::cast_precision_loss)]
    let unit = (h % 1000) as f64 / 1000.0;
    if round == 0 {
        Duration::from_millis((unit * 2000.0) as u64)
    } else {
        base.mul_f64(0.9 + unit * 0.2)
    }
}

impl Hub {
    /// A hub that runs its polls on `runtime`.
    pub fn new(runtime: Handle) -> Self {
        let (tx, _) = watch::channel(Arc::new(StatusSnapshot::default()));
        Self {
            inner: Arc::new(Inner {
                runtime,
                running: Mutex::new(Vec::new()),
                states: RwLock::new(BTreeMap::new()),
                tx,
            }),
        }
    }

    /// Replaces the sources. The state of sources that stay (same id) is kept, so a reload of
    /// the configuration does not reset what is known.
    pub fn set_sources(&self, sources: Vec<Arc<dyn StatusSource>>) {
        let mut running = self.inner.running.lock();
        for r in running.drain(..) {
            r.cancel.cancel();
        }
        {
            let mut states = self.inner.states.write();
            states.retain(|id, _| sources.iter().any(|s| s.id() == *id));
            for s in &sources {
                let entry = states
                    .entry(s.id())
                    .or_insert_with(|| SourceState::new(s.name()));
                entry.name = s.name();
            }
        }
        for source in sources {
            let id = source.id();
            if running.iter().any(|r| r.id == id) {
                tracing::warn!(%id, "status source registered twice; the second one is ignored");
                continue;
            }
            let cancel = CancellationToken::new();
            let poll_now = Arc::new(Notify::new());
            self.inner.runtime.spawn(poll_loop(
                self.inner.clone(),
                source,
                cancel.clone(),
                poll_now.clone(),
            ));
            running.push(Running {
                id,
                cancel,
                poll_now,
            });
        }
        drop(running);
        self.inner.publish();
    }

    /// Asks every source to poll now (when the launcher opens), unless it just did.
    pub fn refresh(&self) {
        // Never both locks at once here: `set_sources` takes `running`, then `states`; taking
        // them the other way round could leave both waiting for each other.
        let targets: Vec<(String, Arc<Notify>)> = self
            .inner
            .running
            .lock()
            .iter()
            .map(|r| (r.id.clone(), r.poll_now.clone()))
            .collect();
        let states = self.inner.states.read();
        for (id, poll_now) in targets {
            let busy = states.get(&id).is_some_and(|s| {
                s.polling || s.last_poll.is_some_and(|t| t.elapsed() < REFRESH_GAP)
            });
            if !busy {
                poll_now.notify_one();
            }
        }
    }

    /// The current state.
    pub fn snapshot(&self) -> Arc<StatusSnapshot> {
        self.inner.tx.borrow().clone()
    }

    /// Receives every changed snapshot.
    pub fn subscribe(&self) -> watch::Receiver<Arc<StatusSnapshot>> {
        self.inner.tx.subscribe()
    }

    /// Stops all polling.
    pub fn stop(&self) {
        self.set_sources(Vec::new());
    }
}

async fn poll_loop(
    inner: Arc<Inner>,
    source: Arc<dyn StatusSource>,
    cancel: CancellationToken,
    poll_now: Arc<Notify>,
) {
    let id = source.id();
    let interval = source.interval().max(MIN_INTERVAL);
    let limit = source.poll_timeout();
    let mut round = 0u64;
    loop {
        tokio::select! {
            () = cancel.cancelled() => return,
            () = tokio::time::sleep(jitter(&id, round, interval)) => {}
            () = poll_now.notified() => {}
        }
        round += 1;
        if let Some(state) = inner.states.write().get_mut(&id) {
            state.polling = true;
        }
        let result = tokio::select! {
            () = cancel.cancelled() => return,
            r = tokio::time::timeout(limit, source.poll()) => r,
        };
        if cancel.is_cancelled() {
            return;
        }
        let now = SystemTime::now();
        {
            let mut states = inner.states.write();
            let Some(state) = states.get_mut(&id) else {
                return;
            };
            state.last_poll = Some(Instant::now());
            state.polling = false;
            match result {
                Ok(Ok(checks)) => state.observe(checks, now),
                Ok(Err(e)) => {
                    tracing::debug!(%id, error = %e, "status poll failed");
                    state.fail(e.message);
                }
                Err(_) => state.fail(format!("no answer within {}s", limit.as_secs())),
            }
        }
        inner.publish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use scry_core::ProviderError;

    /// Plays a script of poll results, then repeats the last one.
    struct Script {
        id: &'static str,
        results: Mutex<VecDeque<Result<Vec<Check>, ProviderError>>>,
        last: Mutex<Option<Result<Vec<Check>, ProviderError>>>,
        polls: Mutex<u32>,
    }

    impl Script {
        fn new(id: &'static str, results: Vec<Result<Vec<Check>, ProviderError>>) -> Arc<Self> {
            Arc::new(Self {
                id,
                results: Mutex::new(results.into()),
                last: Mutex::new(None),
                polls: Mutex::new(0),
            })
        }
    }

    #[async_trait]
    impl StatusSource for Script {
        fn id(&self) -> String {
            self.id.to_owned()
        }
        fn name(&self) -> String {
            self.id.to_uppercase()
        }
        fn interval(&self) -> Duration {
            Duration::from_secs(10)
        }
        async fn poll(&self) -> Result<Vec<Check>, ProviderError> {
            *self.polls.lock() += 1;
            let next = self.results.lock().pop_front();
            match next {
                Some(r) => {
                    *self.last.lock() = Some(r.clone());
                    r
                }
                None => self.last.lock().clone().unwrap_or(Ok(Vec::new())),
            }
        }
    }

    fn node(h: Health) -> Result<Vec<Check>, ProviderError> {
        Ok(vec![Check::new("node/pve1", "pve1", h)])
    }

    async fn settle(hub: &Hub, polls: u32, source: &Script) -> Arc<StatusSnapshot> {
        // Paused time: advancing it runs the polls one after another.
        for _ in 0..200 {
            if *source.polls.lock() >= polls {
                break;
            }
            tokio::time::advance(Duration::from_secs(3)).await;
            tokio::task::yield_now().await;
        }
        tokio::task::yield_now().await;
        hub.snapshot()
    }

    #[tokio::test(start_paused = true)]
    async fn a_single_bad_poll_is_no_outage() {
        let s = Script::new(
            "px",
            vec![
                node(Health::Ok),
                node(Health::Down),
                node(Health::Ok),
                node(Health::Down),
                node(Health::Down),
            ],
        );
        let hub = Hub::new(Handle::current());
        hub.set_sources(vec![s.clone()]);
        let snap = settle(&hub, 1, &s).await;
        assert_eq!(snap.sources[0].checks[0].health, Health::Ok);
        let snap = settle(&hub, 2, &s).await;
        assert_eq!(
            snap.sources[0].checks[0].health,
            Health::Ok,
            "not confirmed yet"
        );
        let snap = settle(&hub, 3, &s).await;
        assert_eq!(snap.sources[0].checks[0].health, Health::Ok);
        let snap = settle(&hub, 5, &s).await;
        assert_eq!(
            snap.sources[0].checks[0].health,
            Health::Down,
            "two in a row"
        );
        assert_eq!(snap.sources[0].health, Health::Down);
        assert_eq!(snap.summary.down, 1);
        let history = &snap.sources[0].checks[0].history;
        assert_eq!((history[0].from, history[0].to), (Health::Ok, Health::Down));
    }

    #[tokio::test(start_paused = true)]
    async fn recovery_is_reported_at_once_and_failures_after_two_polls() {
        let s = Script::new(
            "px",
            vec![
                node(Health::Degraded),
                node(Health::Ok),
                Err(ProviderError::failed("unreachable")),
                Err(ProviderError::failed("unreachable")),
            ],
        );
        let hub = Hub::new(Handle::current());
        hub.set_sources(vec![s.clone()]);
        assert_eq!(
            settle(&hub, 1, &s).await.sources[0].health,
            Health::Degraded
        );
        assert_eq!(
            settle(&hub, 2, &s).await.sources[0].health,
            Health::Ok,
            "better at once"
        );
        let snap = settle(&hub, 3, &s).await;
        assert_eq!(snap.sources[0].error, None, "one failure is not confirmed");
        let snap = settle(&hub, 4, &s).await;
        assert_eq!(snap.sources[0].error.as_deref(), Some("unreachable"));
        assert_eq!(snap.sources[0].health, Health::Down);
        assert_eq!(snap.summary.down, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn reloading_keeps_the_state_of_remaining_sources() {
        let a = Script::new("a", vec![node(Health::Ok)]);
        let b = Script::new("b", vec![node(Health::Degraded)]);
        let hub = Hub::new(Handle::current());
        let mut rx = hub.subscribe();
        hub.set_sources(vec![a.clone(), b.clone()]);
        settle(&hub, 1, &a).await;
        let snap = settle(&hub, 1, &b).await;
        assert_eq!(snap.sources.len(), 2);
        assert!(rx.has_changed().unwrap());
        rx.borrow_and_update();
        // b goes, a stays with what is known.
        hub.set_sources(vec![a.clone()]);
        let snap = hub.snapshot();
        assert_eq!(snap.sources.len(), 1);
        assert_eq!(
            snap.sources[0].checks.len(),
            1,
            "known before its next poll"
        );
        hub.stop();
        assert!(hub.snapshot().sources.is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_polls_now_but_not_twice_in_a_row() {
        let s = Script::new("px", vec![node(Health::Ok)]);
        let hub = Hub::new(Handle::current());
        hub.set_sources(vec![s.clone()]);
        settle(&hub, 1, &s).await;
        let before = *s.polls.lock();
        hub.refresh();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;
        assert_eq!(*s.polls.lock(), before, "polled just now");
        tokio::time::advance(REFRESH_GAP + Duration::from_millis(1)).await;
        hub.refresh();
        for _ in 0..5 {
            tokio::task::yield_now().await;
        }
        assert!(*s.polls.lock() > before);
    }

    #[test]
    fn jitter_spreads_polls() {
        let base = Duration::from_secs(60);
        let first = jitter("a", 0, base);
        assert!(first <= Duration::from_secs(2));
        for round in 1..50 {
            let d = jitter("a", round, base);
            assert!(d >= base.mul_f64(0.9) && d <= base.mul_f64(1.1), "{d:?}");
        }
        assert_ne!(jitter("a", 3, base), jitter("b", 3, base));
    }

    #[test]
    fn vanished_checks_are_dropped_and_new_ones_taken_as_they_are() {
        let mut s = SourceState::new("x".into());
        let now = SystemTime::now();
        s.observe(
            vec![
                Check::new("a", "a", Health::Ok),
                Check::new("b", "b", Health::Ok),
            ],
            now,
        );
        s.observe(
            vec![
                Check::new("b", "b", Health::Ok).detail("fine"),
                Check::new("c", "c", Health::Down),
                Check::new("d", "d", Health::Unknown),
            ],
            now,
        );
        let st = s.status("x");
        let ids: Vec<_> = st.checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["d", "b"], "a new problem waits for its confirmation");
        assert_eq!(
            st.checks[1].detail.as_deref(),
            Some("fine"),
            "details update at once"
        );
        s.observe(
            vec![
                Check::new("b", "b", Health::Ok),
                Check::new("c", "c", Health::Down),
            ],
            now,
        );
        let st = s.status("x");
        let ids: Vec<_> = st.checks.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["c", "b"], "confirmed on the second poll, worst first");
        assert_eq!(
            (st.checks[0].history[0].from, st.checks[0].history[0].to),
            (Health::Ok, Health::Down)
        );
    }

    #[test]
    fn first_answers_count_as_they_are_and_streaks_of_bad_states_confirm() {
        let mut s = SourceState::new("x".into());
        let now = SystemTime::now();
        assert_eq!(s.status("x").health, Health::Unknown, "no answer yet");
        s.observe(vec![Check::new("a", "a", Health::Down)], now);
        assert_eq!(
            s.status("x").health,
            Health::Down,
            "the first answer as it is"
        );
        let mut s = SourceState::new("x".into());
        s.observe(vec![Check::new("w", "w", Health::Ok).detail("2/2")], now);
        s.observe(
            vec![Check::new("w", "w", Health::Degraded).detail("1/2")],
            now,
        );
        let st = s.status("x");
        assert_eq!(st.checks[0].health, Health::Ok);
        assert_eq!(
            st.checks[0].detail.as_deref(),
            Some("2/2"),
            "the shown detail fits the shown state"
        );
        s.observe(vec![Check::new("w", "w", Health::Down).detail("0/2")], now);
        let st = s.status("x");
        assert_eq!(
            st.checks[0].health,
            Health::Degraded,
            "the better of the bad states"
        );
        assert_eq!(st.checks[0].detail.as_deref(), Some("0/2"));
    }

    #[test]
    fn refresh_and_set_sources_never_wait_for_each_other() {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let hub = Hub::new(rt.handle().clone());
        let source = Script::new("px", vec![node(Health::Ok)]);
        hub.set_sources(vec![source.clone()]);
        let (tx, rx) = std::sync::mpsc::channel();
        let opener = {
            let hub = hub.clone();
            let tx = tx.clone();
            std::thread::spawn(move || {
                for _ in 0..50_000 {
                    hub.refresh();
                }
                let _ = tx.send(());
            })
        };
        let reloader = {
            let hub = hub.clone();
            std::thread::spawn(move || {
                for _ in 0..5_000 {
                    hub.set_sources(vec![source.clone()]);
                }
                let _ = tx.send(());
            })
        };
        for _ in 0..2 {
            assert!(
                rx.recv_timeout(Duration::from_secs(60)).is_ok(),
                "refresh and set_sources wait for each other"
            );
        }
        opener.join().unwrap();
        reloader.join().unwrap();
        hub.stop();
    }
}
