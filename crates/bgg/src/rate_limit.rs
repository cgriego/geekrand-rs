//! Spacing between requests.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::{self, Instant};

/// Spaces calls to [`wait`](Self::wait) at least an interval apart, across every task that shares it.
#[derive(Debug)]
pub(crate) struct RateLimiter {
    interval: Duration,
    // Held for a whole wait, so calls go one at a time in the order they came: tokio's Mutex is fair.
    turn: tokio::sync::Mutex<()>,
    // Locked only briefly and never across an `.await`, so the queue can be measured while a call sleeps.
    state: Mutex<State>,
}

#[derive(Debug)]
struct State {
    // When the next call may go.
    next: Instant,
    // Calls inside `wait`, including one sleeping until its slot.
    waiting_count: u32,
}

impl RateLimiter {
    /// A limiter whose first call goes at once.
    pub(crate) fn new(interval: Duration) -> Self {
        Self {
            interval,
            turn: tokio::sync::Mutex::new(()),
            state: Mutex::new(State {
                next: Instant::now(),
                waiting_count: 0,
            }),
        }
    }

    /// Waits for the next free slot, then takes it. A call dropped before its slot leaves the slot to
    /// the next, since `next` only moves once the sleep is over.
    pub(crate) async fn wait(&self) {
        let _waiting = Waiting::new(self);
        let _turn = self.turn.lock().await;
        let next = self.state().next;
        time::sleep_until(next).await;
        self.state().next = Instant::now() + self.interval;
    }

    /// How many calls are waiting for a slot, including one sleeping until its slot comes.
    pub(crate) fn waiting_count(&self) -> u32 {
        self.state().waiting_count
    }

    /// About how long a call made now would wait for its slot: until the next slot, plus an interval for
    /// each call ahead. Calls that give up later make it an overestimate.
    pub(crate) fn estimated_wait(&self) -> Duration {
        let state = self.state();
        state.next.saturating_duration_since(Instant::now()) + self.interval * state.waiting_count
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // A panic while the lock was held would poison it, but every update leaves `State` whole.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Counts a call as waiting until it's dropped, whether the call took its slot or gave up.
struct Waiting<'a>(&'a RateLimiter);

impl<'a> Waiting<'a> {
    fn new(limiter: &'a RateLimiter) -> Self {
        limiter.state().waiting_count += 1;
        Self(limiter)
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.state().waiting_count -= 1;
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

    #[tokio::test(start_paused = true)]
    async fn an_idle_limiter_has_no_wait() {
        let limiter = RateLimiter::new(INTERVAL);

        assert_eq!(limiter.waiting_count(), 0);
        assert_eq!(limiter.estimated_wait(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn the_estimate_counts_the_next_slot_and_each_caller_ahead() {
        let limiter = RateLimiter::new(INTERVAL);
        limiter.wait().await;
        // One second in, one caller sleeps until its slot at 5s and one queues for 10s.
        let probe = async {
            time::sleep(Duration::from_secs(1)).await;
            (limiter.waiting_count(), limiter.estimated_wait())
        };

        let ((waiting_count, estimate), (), ()) =
            tokio::join!(probe, limiter.wait(), limiter.wait());

        assert_eq!(waiting_count, 2);
        assert_eq!(
            estimate,
            Duration::from_secs(14),
            "a new caller's slot at 15s"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_caller_that_gives_up_stops_counting() {
        let limiter = RateLimiter::new(INTERVAL);
        limiter.wait().await;

        let given_up = time::timeout(Duration::from_secs(1), limiter.wait()).await;

        assert!(given_up.is_err(), "the wait should have given up");
        assert_eq!(limiter.waiting_count(), 0);
        assert_eq!(limiter.estimated_wait(), Duration::from_secs(4));
    }
}
