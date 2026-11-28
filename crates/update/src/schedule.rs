//! When the next automatic check is due: an interval after the last successful check, failed
//! checks retried with a growing delay.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Delay of the first retry after a failure (doubled for every further failure).
pub const FIRST_RETRY_SECS: u64 = 120;
/// Longest delay between retries (it is never longer than the interval either).
pub const MAX_RETRY_SECS: u64 = 6 * 3600;
/// Longest time the updater sleeps without looking at the clock again (the monotonic clock may
/// stand still while the computer sleeps).
pub const MAX_SLEEP: Duration = Duration::from_secs(15 * 60);
/// A last check further in the future than this means the clock was set back: check again.
const CLOCK_SKEW_SECS: u64 = 24 * 3600;

/// The current time as a Unix time in seconds.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The updater's clock (a fake in tests).
pub trait Clock: Send + Sync {
    /// The current Unix time in seconds.
    fn now(&self) -> u64;

    /// Longest time the updater waits without looking at the clock again.
    fn max_sleep(&self) -> Duration {
        MAX_SLEEP
    }
}

/// The system clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        unix_now()
    }
}

/// Delay before the retry after `failures` failed checks in a row: 2 minutes, doubled for every
/// further failure, at most 6 hours and never longer than the interval.
pub fn retry_delay(failures: u32, interval_secs: u64) -> u64 {
    let doubled = FIRST_RETRY_SECS.saturating_mul(1u64 << failures.saturating_sub(1).min(20));
    doubled.min(MAX_RETRY_SECS).min(interval_secs).max(1)
}

/// What decides when the next check is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Schedule {
    /// The check interval in seconds.
    pub interval_secs: u64,
    /// The last successful check (`None`: never, or for another channel).
    pub last_check: Option<u64>,
    /// Failed checks in a row.
    pub failures: u32,
    /// When the last of them failed.
    pub last_failure: Option<u64>,
    /// No check before this time (the delay after starting).
    pub not_before: u64,
}

/// When the next check is due (Unix time; a time `<= now` means "now").
///
/// A check is due an interval after the last successful one, at once without one (or when the
/// clock was set back far behind it). Failures while a check was due are retried after
/// [`retry_delay`]; a failure of an early check ("Check now") does not move the regular check.
pub fn next_check(s: &Schedule, now: u64) -> u64 {
    let due = match s.last_check {
        Some(t) if t <= now.saturating_add(CLOCK_SKEW_SECS) => t.saturating_add(s.interval_secs),
        _ => 0,
    };
    let due = match s.last_failure {
        Some(failed) if s.failures > 0 && failed >= due => {
            failed.saturating_add(retry_delay(s.failures, s.interval_secs))
        }
        _ => due,
    };
    due.max(s.not_before)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000;
    const DAY: u64 = 86_400;

    #[test]
    fn scheduling() {
        let s = Schedule {
            interval_secs: DAY,
            ..Schedule::default()
        };
        assert_eq!(next_check(&s, T0), 0, "never checked: due now");
        let s = Schedule {
            last_check: Some(T0),
            ..s
        };
        assert_eq!(next_check(&s, T0 + 10), T0 + DAY);
        // The clock was set back by more than a day: check again.
        assert_eq!(next_check(&s, T0 - 2 * DAY), 0);
        // Failures while due are retried with a growing delay.
        let failing = Schedule {
            failures: 1,
            last_failure: Some(T0 + DAY),
            ..s
        };
        assert_eq!(next_check(&failing, T0 + DAY), T0 + DAY + FIRST_RETRY_SECS);
        let failing = Schedule {
            failures: 3,
            ..failing
        };
        assert_eq!(
            next_check(&failing, T0 + DAY),
            T0 + DAY + 4 * FIRST_RETRY_SECS
        );
        // A failed early check ("Check now") does not move the regular check.
        let early = Schedule {
            failures: 1,
            last_failure: Some(T0 + 100),
            ..s
        };
        assert_eq!(next_check(&early, T0 + 100), T0 + DAY);
        // Not before the start-up delay.
        let starting = Schedule {
            not_before: T0 + 15,
            interval_secs: DAY,
            ..Schedule::default()
        };
        assert_eq!(next_check(&starting, T0), T0 + 15);
    }

    #[test]
    fn retry_delays() {
        assert_eq!(retry_delay(1, DAY), 120);
        assert_eq!(retry_delay(2, DAY), 240);
        assert_eq!(retry_delay(8, DAY), 15_360);
        assert_eq!(retry_delay(9, DAY), MAX_RETRY_SECS, "at most 6 hours");
        assert_eq!(retry_delay(u32::MAX, DAY), MAX_RETRY_SECS);
        assert_eq!(retry_delay(8, 3600), 3600, "never longer than the interval");
        assert_eq!(retry_delay(0, DAY), 120);
    }
}
