//! Spacing between requests.

use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::{self, Instant};

/// Spaces calls to [`wait`](Self::wait) at least an interval apart, across every task that shares it.
#[derive(Debug)]
pub(crate) struct RateLimiter {
    interval: Duration,
    // When the next call may go.
    next: Mutex<Instant>,
}

impl RateLimiter {
    /// A limiter whose first call goes at once.
    pub(crate) fn new(interval: Duration) -> Self {
        Self {
            interval,
            next: Mutex::new(Instant::now()),
        }
    }

    /// Waits for the next free slot, then takes it.
    pub(crate) async fn wait(&self) {
        // Holding the lock through the sleep queues later callers behind this one, in the order they
        // called: tokio's Mutex is fair.
        let mut next = self.next.lock().await;
        time::sleep_until(*next).await;
        *next = Instant::now() + self.interval;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INTERVAL: Duration = Duration::from_secs(5);

    #[tokio::test(start_paused = true)]
    async fn waits_go_an_interval_apart_in_the_order_they_came() {
        let limiter = RateLimiter::new(INTERVAL);
        let start = Instant::now();
        let waited = || async {
            limiter.wait().await;
            start.elapsed()
        };

        let times = tokio::join!(waited(), waited(), waited());

        assert_eq!(
            times,
            (Duration::ZERO, INTERVAL, INTERVAL * 2),
            "each wait's time since the start"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn after_a_quiet_spell_the_next_wait_goes_at_once_and_later_ones_are_spaced() {
        let limiter = RateLimiter::new(INTERVAL);
        limiter.wait().await;
        time::sleep(INTERVAL * 12).await;
        let start = Instant::now();
        let waited = || async {
            limiter.wait().await;
            start.elapsed()
        };

        let times = tokio::join!(waited(), waited(), waited());

        assert_eq!(
            times,
            (Duration::ZERO, INTERVAL, INTERVAL * 2),
            "each wait's time since the quiet spell ended"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_wait_given_up_frees_its_slot_for_the_next() {
        let limiter = RateLimiter::new(INTERVAL);
        limiter.wait().await;
        let start = Instant::now();
        // Polled first, so it holds the slot at INTERVAL while the other waits behind it.
        let given_up = time::timeout(INTERVAL / 2, limiter.wait());
        let next = async {
            limiter.wait().await;
            start.elapsed()
        };

        let (given_up, next) = tokio::join!(given_up, next);

        assert!(given_up.is_err(), "the first wait should have given up");
        assert_eq!(next, INTERVAL, "the next wait should take the freed slot");
    }
}
