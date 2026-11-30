//! The injectable clock. Every window boundary, `resets_at`, `retry_after`, backoff, and
//! timeout in the gateway reads time through [`Clock`], always in UTC, so tests never wait.

use std::sync::Mutex;
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};

use crate::ai::BoxFuture;

pub trait Clock: Send + Sync {
    /// The current instant (UTC).
    fn now(&self) -> Timestamp;

    /// Completes once `duration` has passed on this clock.
    fn sleep(&self, duration: Duration) -> BoxFuture<'_, ()>;
}

/// Wall-clock time and Tokio timers.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Timestamp {
        Timestamp::now()
    }

    fn sleep(&self, duration: Duration) -> BoxFuture<'_, ()> {
        Box::pin(tokio::time::sleep(duration))
    }
}

/// A clock that moves only when told to. `sleep` returns at once and moves the clock forward by
/// the requested duration, and every sleep is recorded.
#[derive(Debug)]
pub struct ManualClock {
    now: Mutex<Timestamp>,
    sleeps: Mutex<Vec<Duration>>,
}

impl ManualClock {
    pub fn new(start: Timestamp) -> Self {
        Self {
            now: Mutex::new(start),
            sleeps: Mutex::new(Vec::new()),
        }
    }

    pub fn set(&self, now: Timestamp) {
        *self.now.lock().expect("clock lock") = now;
    }

    pub fn advance(&self, by: Duration) {
        let mut now = self.now.lock().expect("clock lock");
        *now = add(*now, by);
    }

    /// Every duration passed to [`Clock::sleep`], in order.
    pub fn sleeps(&self) -> Vec<Duration> {
        self.sleeps.lock().expect("clock lock").clone()
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        *self.now.lock().expect("clock lock")
    }

    fn sleep(&self, duration: Duration) -> BoxFuture<'_, ()> {
        // The clock moves when the future is first polled, not when it is created: a timeout
        // that loses its race against an answer never moves the clock.
        Box::pin(async move {
            self.sleeps.lock().expect("clock lock").push(duration);
            self.advance(duration);
        })
    }
}

/// `at + by`, saturating at the largest representable instant.
pub(crate) fn add(at: Timestamp, by: Duration) -> Timestamp {
    SignedDuration::try_from(by)
        .ok()
        .and_then(|by| at.checked_add(by).ok())
        .unwrap_or(Timestamp::MAX)
}

/// The time from `now` until `later`, or zero when `later` is not after `now`.
pub(crate) fn until(now: Timestamp, later: Timestamp) -> Duration {
    let nanos = later.as_nanosecond() - now.as_nanosecond();
    u64::try_from(nanos).map_or(Duration::ZERO, Duration::from_nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn manual_sleep_moves_time_without_waiting() {
        let start = Timestamp::from_second(1_800_000_000).unwrap();
        let clock = ManualClock::new(start);
        let pending = clock.sleep(Duration::from_secs(5));
        assert_eq!(
            clock.now(),
            start,
            "creating a sleep does not move the clock"
        );
        pending.await;
        assert_eq!(clock.now(), add(start, Duration::from_secs(5)));
        assert_eq!(clock.sleeps(), vec![Duration::from_secs(5)]);
        assert_eq!(until(start, clock.now()), Duration::from_secs(5));
        assert_eq!(until(clock.now(), start), Duration::ZERO);
    }
}
