use std::path::PathBuf;
use std::time::Duration;

use reqwest::StatusCode;

/// Errors returned by this crate.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// BGG answered with an `<errors>` document, for example for an unknown username.
    #[error("BGG returned an error: {}", .messages.join("; "))]
    Api { messages: Vec<String> },

    /// The response body wasn't the XML document we expected.
    #[error("could not parse BGG response")]
    Parse(#[from] quick_xml::DeError),

    /// The application token file couldn't be read.
    #[error("could not read the BGG application token from {}", .path.display())]
    ApplicationTokenFile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// The application token file holds nothing but whitespace.
    #[error("the BGG application token file {} is blank", .path.display())]
    BlankApplicationTokenFile { path: PathBuf },

    /// The application token was nothing but whitespace.
    #[error("the BGG application token is blank")]
    BlankApplicationToken,

    /// BGG answered 401 Unauthorized: the application token is invalid, revoked or not yet approved.
    /// Retrying won't help. `message` is the response body, which BGG leaves empty for some causes.
    #[error("BGG rejected the application token{}", detail(.message.as_deref()))]
    Unauthorized {
        message: Option<String>,
        #[source]
        source: reqwest::Error,
    },

    /// BGG didn't finish responding within `after`, the time allowed for one request. It may be busy;
    /// trying again later may work.
    #[error("BGG didn't finish responding within {after:?}")]
    Timeout {
        after: Duration,
        #[source]
        source: reqwest::Error,
    },

    /// BGG can't serve the request now but may later: it answered 429 Too Many Requests, 500 Internal Server
    /// Error, as it can under too much load, or 503 Service Unavailable. Either the client's attempts ran out or
    /// BGG asked for a wait longer than the client retries after. `retry_after` is how long BGG asked the
    /// client to wait, when its `Retry-After` header gave a number of seconds.
    #[error("BGG is unavailable for now: {status}")]
    Unavailable {
        status: StatusCode,
        retry_after: Option<Duration>,
        #[source]
        source: reqwest::Error,
    },

    /// The HTTP request failed, or BGG answered with an error status not covered by another variant.
    #[error("HTTP request to BGG failed")]
    Http(#[source] reqwest::Error),

    /// A collection request was given a username that's empty or nothing but whitespace.
    #[error("a BGG username can't be blank")]
    BlankUsername,

    /// A thing type was parsed from a name that's empty or nothing but whitespace.
    #[error("a BGG thing type can't be blank")]
    BlankThingType,

    /// A `thing` request was given no ids, or more distinct ids than [`ThingQuery::MAX_IDS`](crate::ThingQuery::MAX_IDS).
    #[error(
        "a thing request takes 1 to {} distinct ids, not {count}",
        crate::ThingQuery::MAX_IDS
    )]
    ThingIdCount { count: usize },
}

/// `": message"`, or nothing without a message.
fn detail(message: Option<&str>) -> String {
    message.map_or_else(String::new, |message| format!(": {message}"))
}
