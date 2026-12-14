//! When to try a failed request again.

use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{HeaderMap, RETRY_AFTER};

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
    /// was the last attempt. BGG's `requested` delay, if any, is the least the wait can be; past `max_delay`
    /// there's no retry, rather than one sooner than BGG asked.
    pub(crate) fn delay_after(
        &self,
        attempt: u32,
        requested: Option<Duration>,
    ) -> Option<Duration> {
        let within_max = requested.is_none_or(|requested| requested <= self.max_delay);
        (attempt < self.max_attempts && within_max).then(|| {
            let doublings = 2_u32.saturating_pow(attempt.saturating_sub(1));
            let backoff = self
                .first_delay
                .saturating_mul(doublings)
                .min(self.max_delay);
            requested.map_or(backoff, |requested| requested.max(backoff))
        })
    }
}

/// Whether BGG may answer differently if asked again later: a timeout, or BGG unavailable for now.
pub(crate) fn is_retryable(error: &Error) -> bool {
    matches!(error, Error::Timeout { .. } | Error::Unavailable { .. })
}

/// How long BGG asked the client to wait before asking again, if it said.
pub(crate) fn requested_delay(error: &Error) -> Option<Duration> {
    match error {
        Error::Unavailable { retry_after, .. } => *retry_after,
        _ => None,
    }
}

/// Whether a response with `status` and `retry_after` says BGG can't serve the request now but may later:
/// 429 Too Many Requests and 503 Service Unavailable always, and 500 Internal Server Error only with a
/// `Retry-After`, since without one it says nothing about trying again.
pub(crate) fn is_unavailable(status: StatusCode, retry_after: Option<Duration>) -> bool {
    match status {
        StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE => true,
        StatusCode::INTERNAL_SERVER_ERROR => retry_after.is_some(),
        _ => false,
    }
}

/// How long a response's `Retry-After` header asks the client to wait, when it gives a number of seconds.
/// The other form, an HTTP date, is ignored.
pub(crate) fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let seconds = headers.get(RETRY_AFTER)?.to_str().ok()?.parse().ok()?;
    Some(Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use reqwest::header::HeaderValue;

    use super::*;

    /// Headers with this `Retry-After` value.
    fn retry_after_header(value: &[u8]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(RETRY_AFTER, HeaderValue::from_bytes(value).unwrap());
        headers
    }

    #[test]
    fn a_requested_delay_longer_than_the_backoff_is_waited_instead() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 10);

        assert_eq!(policy.delay_after(1, Some(30 * SECOND)), Some(30 * SECOND));
    }

    #[test]
    fn a_requested_delay_shorter_than_the_backoff_changes_nothing() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 10);

        assert_eq!(policy.delay_after(3, Some(SECOND)), Some(4 * SECOND));
    }

    #[test]
    fn a_requested_delay_of_the_max_is_waited() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 10);

        assert_eq!(policy.delay_after(1, Some(60 * SECOND)), Some(60 * SECOND));
    }

    #[test]
    fn a_requested_delay_past_the_max_means_no_retry() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 10);

        assert_eq!(policy.delay_after(1, Some(61 * SECOND)), None);
    }

    #[test]
    fn retry_after_in_seconds_is_read() {
        assert_eq!(retry_after(&retry_after_header(b"120")), Some(120 * SECOND));
    }

    #[test]
    fn no_retry_after_is_none() {
        assert_eq!(retry_after(&HeaderMap::new()), None);
    }

    #[test]
    fn a_retry_after_date_is_ignored() {
        assert_eq!(
            retry_after(&retry_after_header(b"Wed, 21 Oct 2015 07:28:00 GMT")),
            None
        );
    }

    #[test]
    fn a_retry_after_that_isn_t_text_is_ignored() {
        assert_eq!(retry_after(&retry_after_header(b"\xff")), None);
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn delays_double_from_the_first() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 10);

        assert_eq!(
            [1, 2, 3, 4].map(|attempt| policy.delay_after(attempt, None)),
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

        assert_eq!(policy.delay_after(3, None), Some(4 * SECOND));
        assert_eq!(policy.delay_after(4, None), Some(5 * SECOND));
    }

    #[test]
    fn delays_far_past_the_max_stay_at_the_max() {
        let policy = RetryPolicy::new(SECOND, 5 * SECOND, u32::MAX);

        assert_eq!(policy.delay_after(u32::MAX - 1, None), Some(5 * SECOND));
    }

    #[test]
    fn there_is_no_retry_after_the_last_attempt() {
        let policy = RetryPolicy::new(SECOND, 60 * SECOND, 3);

        assert_eq!(policy.delay_after(2, None), Some(2 * SECOND));
        assert_eq!(policy.delay_after(3, None), None);
    }
}
