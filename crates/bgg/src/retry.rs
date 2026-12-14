//! When to try a failed request again.

use std::time::Duration;

use reqwest::StatusCode;

use crate::Error;

/// How many attempts to make and how long to wait before each retry: the delay doubles from `first_delay` up to
/// `max_delay`, for at most `max_attempts` attempts in all.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RetryPolicy {
    first_delay: Duration,
    max_delay: Duration,
    max_attempts: u32,
}

impl RetryPolicy {
    pub(crate) const fn new(first_delay: Duration, max_delay: Duration, max_attempts: u32) -> Self {
        Self {
            first_delay,
            max_delay,
            max_attempts,
        }
    }

    /// How long to wait before retrying after attempt number `attempt`, counting from 1, or `None` if that
    /// was the last attempt.
    pub(crate) fn delay_after(&self, attempt: u32) -> Option<Duration> {
        (attempt < self.max_attempts).then(|| {
            let doublings = 2_u32.saturating_pow(attempt.saturating_sub(1));
            self.first_delay
                .saturating_mul(doublings)
                .min(self.max_delay)
        })
    }
}

/// Whether BGG may answer differently if asked again later: a timeout, or a status that says BGG is busy.
pub(crate) fn is_retryable(error: &Error) -> bool {
    match error {
        Error::Timeout { .. } => true,
        Error::Http(source) => source.status().is_some_and(|status| {
            matches!(
                status,
                StatusCode::TOO_MANY_REQUESTS
                    | StatusCode::INTERNAL_SERVER_ERROR
                    | StatusCode::SERVICE_UNAVAILABLE
            )
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn delays_double_from_the_first() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 10);

        assert_eq!(
            [1, 2, 3, 4].map(|attempt| policy.delay_after(attempt)),
            [
                Some(SECOND),
                Some(2 * SECOND),
                Some(4 * SECOND),
                Some(8 * SECOND)
            ]
        );
    }

    #[test]
    fn delays_stop_growing_at_the_max() {
        let policy = RetryPolicy::new(SECOND, 5 * SECOND, 10);

        assert_eq!(policy.delay_after(3), Some(4 * SECOND));
        assert_eq!(policy.delay_after(4), Some(5 * SECOND));
    }

    #[test]
    fn delays_far_past_the_max_stay_at_the_max() {
        let policy = RetryPolicy::new(SECOND, 5 * SECOND, u32::MAX);

        assert_eq!(policy.delay_after(u32::MAX - 1), Some(5 * SECOND));
    }

    #[test]
    fn there_is_no_retry_after_the_last_attempt() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 3);

        assert_eq!(policy.delay_after(2), Some(2 * SECOND));
        assert_eq!(policy.delay_after(3), None);
    }
}
