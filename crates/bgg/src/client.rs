//! The HTTP client for BGG XML API2.

use std::collections::BTreeSet;
use std::time::Duration;

use reqwest::StatusCode;
use secrecy::ExposeSecret;
use tokio::time;
use url::Url;

use crate::rate_limit::RateLimiter;
use crate::retry::{self, RetryPolicy};
use crate::{ApplicationToken, Collection, Error, Thing, ThingId, ThingType};

/// Sends requests to BGG XML API2, authorized by an [`ApplicationToken`], starting each at least
/// [`REQUEST_INTERVAL`](Self::REQUEST_INTERVAL) after the one before.
#[derive(Debug)]
pub struct BggClient {
    http: reqwest::Client,
    application_token: ApplicationToken,
    base_url: Url,
    rate_limiter: RateLimiter,
    attempt_timeout: Duration,
    retry_policy: RetryPolicy,
}

impl BggClient {
    /// BGG XML API2. Without `www`, which BGG says may interfere with request authorization.
    pub const BASE_URL: &str = "https://boardgamegeek.com/xmlapi2";

    /// The least time between the starts of two requests from one client.
    pub const REQUEST_INTERVAL: Duration = Duration::from_secs(5);

    /// The longest one request may take, from connecting until the whole body has arrived. Time spent
    /// waiting for the rate limiter doesn't count.
    pub const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(30);

    /// The most times one call sends its request: the first attempt and up to 3 retries. A request is retried
    /// when it times out or BGG is [unavailable for now](Error::Unavailable).
    pub const MAX_ATTEMPTS: u32 = 4;

    /// The wait before the first retry. Each later wait doubles, up to [`MAX_RETRY_DELAY`](Self::MAX_RETRY_DELAY).
    /// A retry then waits its turn at the rate limiter like any other request.
    pub const FIRST_RETRY_DELAY: Duration = Duration::from_secs(5);

    /// The longest wait before a retry.
    pub const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);

    /// A client for BGG XML API2.
    ///
    /// # Panics
    ///
    /// Never: [`BASE_URL`](Self::BASE_URL) is a valid URL, which a test checks.
    #[must_use]
    #[expect(
        clippy::expect_used,
        reason = "BASE_URL is a constant, valid URL, and a test uses it"
    )]
    pub fn new(application_token: ApplicationToken) -> Self {
        let base_url = Url::parse(Self::BASE_URL).expect("BASE_URL is a valid URL");
        Self::with_base_url(application_token, base_url)
    }

    /// A client for an API at another address, such as a test server.
    #[must_use]
    pub fn with_base_url(application_token: ApplicationToken, base_url: Url) -> Self {
        Self {
            http: reqwest::Client::new(),
            application_token,
            base_url,
            rate_limiter: RateLimiter::new(Self::REQUEST_INTERVAL),
            attempt_timeout: Self::ATTEMPT_TIMEOUT,
            retry_policy: RetryPolicy::new(
                Self::FIRST_RETRY_DELAY,
                Self::MAX_RETRY_DELAY,
                Self::MAX_ATTEMPTS,
            ),
        }
    }

    /// How many requests from this client are waiting for their turn.
    #[must_use]
    pub fn waiting_request_count(&self) -> u32 {
        self.rate_limiter.waiting_count()
    }

    /// About how long a request made now would wait for its turn before it is sent. Requests that give
    /// up while waiting make it an overestimate.
    #[must_use]
    pub fn estimated_wait(&self) -> Duration {
        self.rate_limiter.estimated_wait()
    }

    /// Fetches the collection `query` asks for.
    ///
    /// # Errors
    ///
    /// The errors of [`thing`](Self::thing) for the request, and those of [`Collection::from_xml`] for the
    /// response, such as [`Error::Api`] for an unknown username.
    pub async fn collection(&self, query: &CollectionQuery) -> Result<Collection, Error> {
        let body = self.get("collection", &query.pairs()).await?;

        Collection::from_xml(&body)
    }

    /// Fetches the things `query` asks for.
    ///
    /// # Errors
    ///
    /// [`Error::Unauthorized`] if BGG rejects the application token, [`Error::Unavailable`] if BGG is still
    /// unavailable after the last attempt, [`Error::Timeout`] if the last attempt takes longer than
    /// [`ATTEMPT_TIMEOUT`](Self::ATTEMPT_TIMEOUT), [`Error::Http`] if the request fails or BGG answers with
    /// another error status, and the errors of [`Thing::list_from_xml`] for the response.
    pub async fn thing(&self, query: &ThingQuery) -> Result<Vec<Thing>, Error> {
        let body = self.get("thing", &query.pairs()).await?;

        Thing::list_from_xml(&body)
    }

    /// Sends a GET request to `endpoint` with the application token, retrying with backoff while BGG may answer
    /// differently later, and returns the body of a success response.
    async fn get(&self, endpoint: &str, query: &[(&str, String)]) -> Result<String, Error> {
        let mut attempt = 1;
        loop {
            let result = self.attempt(endpoint, query).await;
            if let Err(error) = &result
                && retry::is_retryable(error)
                && let Some(delay) = self
                    .retry_policy
                    .delay_after(attempt, retry::requested_delay(error))
            {
                time::sleep(delay).await;
                attempt += 1;
            } else {
                return result;
            }
        }
    }

    /// Sends the request once, when the rate limiter allows.
    async fn attempt(&self, endpoint: &str, query: &[(&str, String)]) -> Result<String, Error> {
        self.rate_limiter.wait().await;
        let response = self
            .http
            // Not Url::join, which would replace the base's last path segment unless it ends in `/`.
            .get(format!(
                "{}/{endpoint}",
                self.base_url.as_str().trim_end_matches('/')
            ))
            .bearer_auth(self.application_token.expose_secret())
            .query(query)
            .timeout(self.attempt_timeout)
            .send()
            .await
            .map_err(|source| self.http_error(source))?;

        match response.error_for_status_ref() {
            Ok(_) => response
                .text()
                .await
                .map_err(|source| self.http_error(source)),
            Err(source) if source.status() == Some(StatusCode::UNAUTHORIZED) => {
                // The status is the error; a body that can't be read only loses the detail.
                let message = response
                    .text()
                    .await
                    .ok()
                    .map(|body| body.trim().to_owned())
                    .filter(|message| !message.is_empty());
                Err(Error::Unauthorized { message, source })
            }
            Err(source) if retry::is_unavailable(response.status()) => Err(Error::Unavailable {
                status: response.status(),
                retry_after: retry::retry_after(response.headers()),
                source,
            }),
            Err(source) => Err(Error::Http(source)),
        }
    }

    /// [`Error::Timeout`] if `source` is a timeout, otherwise [`Error::Http`].
    fn http_error(&self, source: reqwest::Error) -> Error {
        if source.is_timeout() {
            Error::Timeout {
                after: self.attempt_timeout,
                source,
            }
        } else {
            Error::Http(source)
        }
    }
}

/// A `collection` request: whose collection, and which of its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionQuery {
    username: String,
    own: CollectionFilter,
    rated: CollectionFilter,
    played: CollectionFilter,
    comment: CollectionFilter,
    trade: CollectionFilter,
    want: CollectionFilter,
    wishlist: CollectionFilter,
    preordered: CollectionFilter,
    want_to_play: CollectionFilter,
    want_to_buy: CollectionFilter,
    previously_owned: CollectionFilter,
    has_parts: CollectionFilter,
    want_parts: CollectionFilter,
    wishlist_priority: Option<WishlistPriority>,
    subtype: Option<ThingType>,
    excluded_subtype: Option<ThingType>,
    stats: bool,
}

impl CollectionQuery {
    /// A request for `username`'s collection, filtered as BGG filters it by default. The username is sent as
    /// given; trimming it is up to the caller.
    ///
    /// # Errors
    ///
    /// [`Error::BlankUsername`] if `username` is empty or nothing but whitespace.
    pub fn new(username: &str) -> Result<Self, Error> {
        if username.trim().is_empty() {
            return Err(Error::BlankUsername);
        }

        Ok(Self {
            username: username.to_owned(),
            own: CollectionFilter::Any,
            rated: CollectionFilter::Any,
            played: CollectionFilter::Any,
            comment: CollectionFilter::Any,
            trade: CollectionFilter::Any,
            want: CollectionFilter::Any,
            wishlist: CollectionFilter::Any,
            preordered: CollectionFilter::Any,
            want_to_play: CollectionFilter::Any,
            want_to_buy: CollectionFilter::Any,
            previously_owned: CollectionFilter::Any,
            has_parts: CollectionFilter::Any,
            want_parts: CollectionFilter::Any,
            wishlist_priority: None,
            subtype: None,
            excluded_subtype: None,
            stats: false,
        })
    }

    /// Which type of thing to list (BGG's `subtype`). BGG lists board games by default, and counts
    /// expansions among them; leave those out with [`exclude_subtype`](Self::exclude_subtype).
    #[must_use]
    pub fn subtype(mut self, subtype: ThingType) -> Self {
        self.subtype = Some(subtype);
        self
    }

    /// Which type of thing to leave out (BGG's `excludesubtype`). Nothing by default.
    #[must_use]
    pub fn exclude_subtype(mut self, subtype: ThingType) -> Self {
        self.excluded_subtype = Some(subtype);
        self
    }

    /// Whether to keep only the games the user owns, or only those they don't (BGG's `own`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn own(mut self, own: CollectionFilter) -> Self {
        self.own = own;
        self
    }

    /// Whether to keep only the items the user has rated, or only the others (BGG's `rated`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn rated(mut self, rated: CollectionFilter) -> Self {
        self.rated = rated;
        self
    }

    /// Whether to keep only the items the user has played, or only the others (BGG's `played`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn played(mut self, played: CollectionFilter) -> Self {
        self.played = played;
        self
    }

    /// Whether to keep only the items the user has commented on, or only the others (BGG's `comment`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn comment(mut self, comment: CollectionFilter) -> Self {
        self.comment = comment;
        self
    }

    /// Whether to keep only the items the user has for trade, or only the others (BGG's `trade`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn trade(mut self, trade: CollectionFilter) -> Self {
        self.trade = trade;
        self
    }

    /// Whether to keep only the items the user wants in trade, or only the others (BGG's `want`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn want(mut self, want: CollectionFilter) -> Self {
        self.want = want;
        self
    }

    /// Whether to keep only the items that are on the user's wishlist, or only the others (BGG's `wishlist`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn wishlist(mut self, wishlist: CollectionFilter) -> Self {
        self.wishlist = wishlist;
        self
    }

    /// Whether to keep only the items the user has preordered, or only the others (BGG's `preordered`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn preordered(mut self, preordered: CollectionFilter) -> Self {
        self.preordered = preordered;
        self
    }

    /// Whether to keep only the items the user wants to play, or only the others (BGG's `wanttoplay`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn want_to_play(mut self, want_to_play: CollectionFilter) -> Self {
        self.want_to_play = want_to_play;
        self
    }

    /// Whether to keep only the items the user wants to buy, or only the others (BGG's `wanttobuy`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn want_to_buy(mut self, want_to_buy: CollectionFilter) -> Self {
        self.want_to_buy = want_to_buy;
        self
    }

    /// Whether to keep only the items the user used to own, or only the others (BGG's `prevowned`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn previously_owned(mut self, previously_owned: CollectionFilter) -> Self {
        self.previously_owned = previously_owned;
        self
    }

    /// Whether to keep only the items the user has spare parts for, or only the others (BGG's `hasparts`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn has_parts(mut self, has_parts: CollectionFilter) -> Self {
        self.has_parts = has_parts;
        self
    }

    /// Whether to keep only the items the user wants parts for, or only the others (BGG's `wantparts`).
    /// [`CollectionFilter::Any`] by default.
    #[must_use]
    pub const fn want_parts(mut self, want_parts: CollectionFilter) -> Self {
        self.want_parts = want_parts;
        self
    }

    /// Keep only the wishlisted items at this priority (BGG's `wishlistpriority`). Any priority by default.
    #[must_use]
    pub const fn wishlist_priority(mut self, priority: WishlistPriority) -> Self {
        self.wishlist_priority = Some(priority);
        self
    }

    /// Whether to include each item's ratings and ranks (BGG's `stats=1`). Off by default.
    #[must_use]
    pub const fn stats(mut self, stats: bool) -> Self {
        self.stats = stats;
        self
    }

    /// The query string's name-value pairs.
    fn pairs(&self) -> Vec<(&'static str, String)> {
        let filters = [
            ("own", self.own),
            ("rated", self.rated),
            ("played", self.played),
            ("comment", self.comment),
            ("trade", self.trade),
            ("want", self.want),
            ("wishlist", self.wishlist),
            ("preordered", self.preordered),
            ("wanttoplay", self.want_to_play),
            ("wanttobuy", self.want_to_buy),
            ("prevowned", self.previously_owned),
            ("hasparts", self.has_parts),
            ("wantparts", self.want_parts),
        ];
        let filters = filters
            .into_iter()
            .filter_map(|(name, filter)| filter.value().map(|value| (name, value)));

        let options = [
            self.wishlist_priority
                .map(|priority| ("wishlistpriority", priority.as_str())),
            self.subtype
                .as_ref()
                .map(|subtype| ("subtype", subtype.as_str())),
            self.excluded_subtype
                .as_ref()
                .map(|subtype| ("excludesubtype", subtype.as_str())),
            self.stats.then_some(("stats", "1")),
        ];

        let mut pairs = vec![("username", self.username.clone())];
        pairs.extend(
            filters
                .chain(options.into_iter().flatten())
                .map(|(name, value)| (name, value.to_owned())),
        );
        pairs
    }
}

/// A wishlist priority, by BGG's label for each of its numbers, 1 to 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WishlistPriority {
    /// 1: "Must have".
    MustHave,
    /// 2: "Love to have".
    LoveToHave,
    /// 3: "Like to have".
    LikeToHave,
    /// 4: "Thinking about it".
    ThinkingAboutIt,
    /// 5: "Don't buy this".
    DontBuyThis,
}

impl WishlistPriority {
    /// BGG's number for it.
    const fn as_str(self) -> &'static str {
        match self {
            Self::MustHave => "1",
            Self::LoveToHave => "2",
            Self::LikeToHave => "3",
            Self::ThinkingAboutIt => "4",
            Self::DontBuyThis => "5",
        }
    }
}

/// How a collection query filters on one of BGG's yes-or-no fields, such as whether the user owns a game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CollectionFilter {
    /// Don't filter on it: BGG's default.
    #[default]
    Any,
    /// Keep only the items where it's set (`1`).
    Only,
    /// Leave out the items where it's set (`0`).
    Excluded,
}

impl CollectionFilter {
    /// The parameter's value, or `None` to leave it out.
    const fn value(self) -> Option<&'static str> {
        match self {
            Self::Any => None,
            Self::Only => Some("1"),
            Self::Excluded => Some("0"),
        }
    }
}

/// A `thing` request: 1 to [`MAX_IDS`](Self::MAX_IDS) distinct things, and what to include with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThingQuery {
    // A set, so each id is sent once, and in the same order whatever order it was given in.
    ids: BTreeSet<ThingId>,
    stats: bool,
}

impl ThingQuery {
    /// The most ids BGG accepts in one `thing` request. Split longer lists with
    /// `ids.chunks(ThingQuery::MAX_IDS)`.
    pub const MAX_IDS: usize = 20;

    /// A request for these things, with nothing optional included. Repeated ids count once.
    ///
    /// # Errors
    ///
    /// [`Error::ThingIdCount`] unless there are 1 to [`MAX_IDS`](Self::MAX_IDS) distinct ids.
    pub fn new(ids: &[ThingId]) -> Result<Self, Error> {
        let ids: BTreeSet<ThingId> = ids.iter().copied().collect();
        if !(1..=Self::MAX_IDS).contains(&ids.len()) {
            return Err(Error::ThingIdCount { count: ids.len() });
        }

        Ok(Self { ids, stats: false })
    }

    /// Whether to include ranks and ratings (BGG's `stats=1`). Off by default.
    #[must_use]
    pub const fn stats(mut self, stats: bool) -> Self {
        self.stats = stats;
        self
    }

    /// The query string's name-value pairs.
    fn pairs(&self) -> Vec<(&'static str, String)> {
        let ids = self
            .ids
            .iter()
            .map(|id| id.get().to_string())
            .collect::<Vec<_>>()
            .join(",");

        let mut pairs = vec![("id", ids)];
        if self.stats {
            pairs.push(("stats", "1".to_owned()));
        }
        pairs
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use wiremock::matchers::{header, method, path, query_param, query_param_is_missing};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    const THING_2013: &str = include_str!("../../../fixtures/thing_2013.xml");
    const COLLECTION_2013: &str = include_str!("../../../fixtures/collection_2013.xml");

    /// The start of a response that promises 100 bytes of body and sends 6.
    const TRUNCATED: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n<items";

    /// A server for responses wiremock can't send: it reads one request, then hands the connection to
    /// `respond` on its own thread. Join the thread to see its panics and get what `respond` returns.
    fn bare_server<T: Send + 'static>(
        respond: impl FnOnce(TcpStream) -> T + Send + 'static,
    ) -> (Url, thread::JoinHandle<T>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 1024];
            while !request.ends_with(b"\r\n\r\n") {
                let read = stream.read(&mut buffer).unwrap();
                request.extend_from_slice(&buffer[..read]);
            }
            respond(stream)
        });
        (base_url.parse().unwrap(), server)
    }

    /// The most attempts a test client makes.
    const TEST_ATTEMPTS: u32 = 3;

    /// A client for `server` that waits neither between requests nor before retries, so tests run quickly.
    fn client(server: &MockServer) -> BggClient {
        let mut client =
            BggClient::with_base_url("abc123".parse().unwrap(), server.uri().parse().unwrap());
        client.rate_limiter = RateLimiter::new(Duration::ZERO);
        client.retry_policy = RetryPolicy::new(Duration::ZERO, Duration::ZERO, TEST_ATTEMPTS);
        client
    }

    /// `ThingId`s for these numbers.
    fn ids(ids: impl IntoIterator<Item = u32>) -> Vec<ThingId> {
        ids.into_iter().map(ThingId::new).collect()
    }

    fn query(ids: &[u32]) -> ThingQuery {
        ThingQuery::new(&self::ids(ids.iter().copied())).unwrap()
    }

    #[test]
    fn thing_query_takes_one_to_max_ids() {
        assert!(ThingQuery::new(&ids([1])).is_ok());
        assert!(ThingQuery::new(&ids(1..=20)).is_ok());
    }

    #[test]
    fn thing_query_sends_each_id_once_in_order() {
        let query = ThingQuery::new(&ids([37111, 36218, 37111])).unwrap();

        assert_eq!(query.pairs(), [("id", "36218,37111".to_owned())]);
    }

    #[test]
    fn thing_query_counts_distinct_ids() {
        let twenty_with_a_repeat = ids((1..=20).chain([1]));

        assert!(ThingQuery::new(&twenty_with_a_repeat).is_ok());
    }

    #[test]
    fn a_blank_username_is_a_blank_username_error() {
        for username in ["", "  \t"] {
            assert!(
                matches!(CollectionQuery::new(username), Err(Error::BlankUsername)),
                "{username:?}"
            );
        }
    }

    /// `cgriego`'s collection query with `own` set to `filter`, as query pairs.
    fn own_pairs(filter: CollectionFilter) -> Vec<(&'static str, String)> {
        CollectionQuery::new("cgriego").unwrap().own(filter).pairs()
    }

    #[test]
    fn collection_query_leaves_out_filters_by_default() {
        assert_eq!(
            CollectionQuery::new("cgriego").unwrap().pairs(),
            [("username", "cgriego".to_owned())]
        );
        assert_eq!(
            own_pairs(CollectionFilter::Any),
            own_pairs(CollectionFilter::default())
        );
    }

    #[test]
    fn collection_query_sends_only_as_1_and_excluded_as_0() {
        assert_eq!(
            own_pairs(CollectionFilter::Only),
            [("username", "cgriego".to_owned()), ("own", "1".to_owned())]
        );
        assert_eq!(
            own_pairs(CollectionFilter::Excluded),
            [("username", "cgriego".to_owned()), ("own", "0".to_owned())]
        );
    }

    /// A `CollectionQuery` builder that sets one yes-or-no filter.
    type FilterBuilder = fn(CollectionQuery, CollectionFilter) -> CollectionQuery;

    #[test]
    fn collection_query_sends_each_yes_or_no_filter_by_bgg_s_name() {
        let filters: [(FilterBuilder, &str); 13] = [
            (CollectionQuery::own, "own"),
            (CollectionQuery::rated, "rated"),
            (CollectionQuery::played, "played"),
            (CollectionQuery::comment, "comment"),
            (CollectionQuery::trade, "trade"),
            (CollectionQuery::want, "want"),
            (CollectionQuery::wishlist, "wishlist"),
            (CollectionQuery::preordered, "preordered"),
            (CollectionQuery::want_to_play, "wanttoplay"),
            (CollectionQuery::want_to_buy, "wanttobuy"),
            (CollectionQuery::previously_owned, "prevowned"),
            (CollectionQuery::has_parts, "hasparts"),
            (CollectionQuery::want_parts, "wantparts"),
        ];

        for (filter, name) in filters {
            let query = filter(
                CollectionQuery::new("cgriego").unwrap(),
                CollectionFilter::Only,
            );

            assert_eq!(
                query.pairs(),
                [("username", "cgriego".to_owned()), (name, "1".to_owned())],
                "{name}"
            );
        }
    }

    #[test]
    fn collection_query_sends_wishlist_priorities_as_bgg_s_numbers() {
        let priorities = [
            (WishlistPriority::MustHave, "1"),
            (WishlistPriority::LoveToHave, "2"),
            (WishlistPriority::LikeToHave, "3"),
            (WishlistPriority::ThinkingAboutIt, "4"),
            (WishlistPriority::DontBuyThis, "5"),
        ];

        for (priority, number) in priorities {
            let query = CollectionQuery::new("cgriego")
                .unwrap()
                .wishlist_priority(priority);

            assert_eq!(
                query.pairs(),
                [
                    ("username", "cgriego".to_owned()),
                    ("wishlistpriority", number.to_owned()),
                ],
                "{priority:?}"
            );
        }
    }

    #[test]
    fn collection_query_sends_subtypes_by_bgg_s_names() {
        let query = CollectionQuery::new("cgriego")
            .unwrap()
            .subtype(ThingType::BoardGame)
            .exclude_subtype(ThingType::BoardGameExpansion);

        assert_eq!(
            query.pairs(),
            [
                ("username", "cgriego".to_owned()),
                ("subtype", "boardgame".to_owned()),
                ("excludesubtype", "boardgameexpansion".to_owned()),
            ]
        );
    }

    #[test]
    fn collection_query_sends_a_subtype_the_crate_does_not_recognize() {
        let query = CollectionQuery::new("cgriego")
            .unwrap()
            .subtype("boardgamecollectible".parse().unwrap());

        assert_eq!(
            query.pairs(),
            [
                ("username", "cgriego".to_owned()),
                ("subtype", "boardgamecollectible".to_owned()),
            ]
        );
    }

    #[test]
    fn collection_query_sends_stats_only_when_asked() {
        let query = CollectionQuery::new("cgriego").unwrap();

        assert_eq!(
            query.clone().stats(true).pairs(),
            [
                ("username", "cgriego".to_owned()),
                ("stats", "1".to_owned()),
            ]
        );
        assert_eq!(
            query.stats(false).pairs(),
            [("username", "cgriego".to_owned())]
        );
    }

    #[tokio::test]
    async fn collection_sends_the_username_and_application_token_and_parses_the_response() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/collection"))
            .and(query_param("username", "cgriego"))
            .and(header("authorization", "Bearer abc123"))
            .respond_with(ResponseTemplate::new(200).set_body_string(COLLECTION_2013))
            .expect(1)
            .mount(&server)
            .await;

        let collection = client(&server)
            .collection(&CollectionQuery::new("cgriego").unwrap())
            .await
            .unwrap();

        assert_eq!(collection, Collection::from_xml(COLLECTION_2013).unwrap());
    }

    #[tokio::test]
    async fn a_collection_request_that_fails_returns_its_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let result = client(&server)
            .collection(&CollectionQuery::new("cgriego").unwrap())
            .await;

        assert!(
            matches!(&result, Err(Error::Http(error)) if error.status() == Some(StatusCode::NOT_FOUND)),
            "{result:?}"
        );
    }

    #[test]
    fn no_ids_is_a_thing_id_count_error() {
        assert!(matches!(
            ThingQuery::new(&[]),
            Err(Error::ThingIdCount { count: 0 })
        ));
    }

    #[test]
    fn more_than_max_ids_is_a_thing_id_count_error() {
        assert!(matches!(
            ThingQuery::new(&ids(1..=21)),
            Err(Error::ThingIdCount { count: 21 })
        ));
    }

    #[test]
    fn new_targets_bgg() {
        let client = BggClient::new("abc123".parse().unwrap());

        assert_eq!(client.base_url.as_str(), BggClient::BASE_URL);
    }

    #[tokio::test]
    async fn thing_sends_the_ids_and_application_token_and_parses_the_response() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/thing"))
            .and(query_param("id", "36218,37111"))
            .and(query_param("stats", "1"))
            .and(header("authorization", "Bearer abc123"))
            .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
            .expect(1)
            .mount(&server)
            .await;

        let things = client(&server)
            .thing(&query(&[37111, 36218]).stats(true))
            .await
            .unwrap();

        assert_eq!(things, Thing::list_from_xml(THING_2013).unwrap());
    }

    #[tokio::test]
    async fn thing_leaves_out_stats_unless_asked() {
        let server = MockServer::start().await;
        Mock::given(query_param_is_missing("stats"))
            .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
            .expect(1)
            .mount(&server)
            .await;

        client(&server).thing(&query(&[37111])).await.unwrap();
    }

    #[tokio::test]
    async fn the_base_url_path_is_kept_with_or_without_a_trailing_slash() {
        let server = MockServer::start().await;
        Mock::given(path("/xmlapi2/thing"))
            .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
            .expect(2)
            .mount(&server)
            .await;

        for base_url in ["xmlapi2", "xmlapi2/"] {
            let base_url = format!("{}/{base_url}", server.uri()).parse().unwrap();
            let client = BggClient::with_base_url("abc123".parse().unwrap(), base_url);

            client.thing(&query(&[37111])).await.unwrap();
        }
    }

    #[tokio::test]
    async fn requests_start_a_request_interval_apart() {
        // Real time: tokio's paused clock jumps ahead to hyper's timers while waiting on the socket.
        let interval = Duration::from_millis(50);
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
            .expect(2)
            .mount(&server)
            .await;
        let mut client = client(&server);
        client.rate_limiter = RateLimiter::new(interval);
        let start = std::time::Instant::now();

        client.thing(&query(&[37111])).await.unwrap();
        client.thing(&query(&[37111])).await.unwrap();

        assert!(start.elapsed() >= interval, "{:?}", start.elapsed());
    }

    #[tokio::test]
    async fn a_new_client_has_no_requests_waiting() {
        let client = BggClient::new("abc123".parse().unwrap());

        assert_eq!(client.waiting_request_count(), 0);
        assert_eq!(client.estimated_wait(), Duration::ZERO);
    }

    #[tokio::test]
    async fn a_base_url_reqwest_cant_send_to_is_an_http_error() {
        let base_url = "ftp://localhost/xmlapi2".parse().unwrap();
        let client = BggClient::with_base_url("abc123".parse().unwrap(), base_url);

        assert!(matches!(
            client.thing(&query(&[37111])).await,
            Err(Error::Http(_))
        ));
    }

    #[tokio::test]
    async fn other_error_statuses_are_http_errors_sent_once() {
        for status in [
            StatusCode::BAD_REQUEST,
            StatusCode::FORBIDDEN,
            StatusCode::NOT_FOUND,
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(status))
                .expect(1)
                .mount(&server)
                .await;

            let result = client(&server).thing(&query(&[37111])).await;

            assert!(
                matches!(&result, Err(Error::Http(error)) if error.status() == Some(status)),
                "{result:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_429_500_or_503_is_retried_until_it_succeeds() {
        for status in [
            StatusCode::TOO_MANY_REQUESTS,
            StatusCode::INTERNAL_SERVER_ERROR,
            StatusCode::SERVICE_UNAVAILABLE,
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(status))
                .up_to_n_times(1)
                .expect(1)
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
                .expect(1)
                .mount(&server)
                .await;

            let result = client(&server).thing(&query(&[37111])).await;

            assert!(result.is_ok(), "{status}: {result:?}");
        }
    }

    #[tokio::test]
    async fn a_lasting_503_is_returned_after_the_last_attempt() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .expect(u64::from(TEST_ATTEMPTS))
            .mount(&server)
            .await;

        let result = client(&server).thing(&query(&[37111])).await;

        assert!(
            matches!(
                &result,
                Err(Error::Unavailable { status: StatusCode::SERVICE_UNAVAILABLE, retry_after: None, source })
                    if source.status() == Some(StatusCode::SERVICE_UNAVAILABLE)
            ),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn a_retry_after_past_the_cap_is_returned_at_once() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "120"))
            .expect(1)
            .mount(&server)
            .await;

        // Bounded, so a client that waits the 120 seconds fails the test instead of stalling it.
        let error = time::timeout(
            Duration::from_secs(5),
            client(&server).thing(&query(&[37111])),
        )
        .await
        .unwrap()
        .unwrap_err();

        assert_eq!(
            error.to_string(),
            "BGG is unavailable for now: 429 Too Many Requests"
        );
        assert!(
            matches!(error, Error::Unavailable { retry_after: Some(after), .. } if after == Duration::from_secs(120)),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn a_timed_out_attempt_is_retried() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(1)))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
            .expect(1)
            .mount(&server)
            .await;
        let mut client = client(&server);
        client.attempt_timeout = Duration::from_millis(50);

        let result = client.thing(&query(&[37111])).await;

        assert!(result.is_ok(), "{result:?}");
    }

    #[tokio::test]
    async fn a_retry_waits_at_least_the_retry_after() {
        // Real time, and a whole second: Retry-After counts in seconds.
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "1"))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(THING_2013))
            .mount(&server)
            .await;
        let mut client = client(&server);
        client.retry_policy = RetryPolicy::new(Duration::ZERO, Duration::from_secs(2), 2);
        let start = std::time::Instant::now();

        client.thing(&query(&[37111])).await.unwrap();

        assert!(
            start.elapsed() >= Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
    }

    #[tokio::test]
    async fn retries_wait_out_the_backoff() {
        // Real time, as in requests_start_a_request_interval_apart.
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;
        let mut client = client(&server);
        client.retry_policy =
            RetryPolicy::new(Duration::from_millis(20), Duration::from_secs(1), 3);
        let start = std::time::Instant::now();

        client.thing(&query(&[37111])).await.unwrap_err();

        // 20ms before the second attempt and 40ms before the third.
        assert!(
            start.elapsed() >= Duration::from_millis(60),
            "{:?}",
            start.elapsed()
        );
    }

    #[tokio::test]
    async fn a_body_cut_off_partway_is_an_http_error() {
        // wiremock always sends whole responses, so a bare server promises 100 bytes and sends 6.
        let (base_url, server) = bare_server(|mut stream| stream.write_all(TRUNCATED).unwrap());
        let client = BggClient::with_base_url("abc123".parse().unwrap(), base_url);

        let result = client.thing(&query(&[37111])).await;

        server.join().unwrap();
        assert!(
            matches!(&result, Err(Error::Http(error)) if error.is_body() || error.is_decode()),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn a_response_slower_than_the_attempt_timeout_is_a_timeout() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_string(THING_2013)
                    .set_delay(Duration::from_secs(1)),
            )
            .expect(u64::from(TEST_ATTEMPTS))
            .mount(&server)
            .await;
        let mut client = client(&server);
        client.attempt_timeout = Duration::from_millis(50);

        let error = client.thing(&query(&[37111])).await.unwrap_err();

        assert_eq!(
            error.to_string(),
            "BGG didn't finish responding within 50ms"
        );
        assert!(
            matches!(&error, Error::Timeout { after, source } if *after == Duration::from_millis(50) && source.is_timeout()),
            "{error:?}"
        );
    }

    #[tokio::test]
    async fn a_body_that_stalls_partway_is_a_timeout() {
        // wiremock always sends whole responses, so a bare server sends 6 of 100 bytes and stops.
        let (base_url, server) = bare_server(|mut stream| {
            stream.write_all(TRUNCATED).unwrap();
            // Returned, so the connection stays open until the test drops it.
            stream
        });
        let mut client = BggClient::with_base_url("abc123".parse().unwrap(), base_url);
        client.attempt_timeout = Duration::from_millis(50);
        // The bare server answers one connection, so no retries.
        client.retry_policy = RetryPolicy::new(Duration::ZERO, Duration::ZERO, 1);

        // Bounded here too, so a client with no timeout fails the test instead of hanging it.
        let result = time::timeout(Duration::from_secs(5), client.thing(&query(&[37111]))).await;

        drop(server.join().unwrap());
        assert!(
            matches!(&result, Ok(Err(Error::Timeout { .. }))),
            "{result:?}"
        );
    }

    #[tokio::test]
    async fn a_401_is_unauthorized_and_sent_once() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&server)
            .await;

        let error = client(&server).thing(&query(&[37111])).await.unwrap_err();

        assert!(
            matches!(error, Error::Unauthorized { message: None, .. }),
            "{error:?}"
        );
        assert_eq!(error.to_string(), "BGG rejected the application token");
    }

    #[tokio::test]
    async fn a_401_keeps_bgg_s_message_and_the_http_error() {
        // The body BGG sent to a request without an application token, 2026-12-13.
        let body = "Unauthorized. See https://boardgamegeek.com/using_the_xml_api";
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401).set_body_string(body))
            .mount(&server)
            .await;

        let error = client(&server).thing(&query(&[37111])).await.unwrap_err();

        assert_eq!(
            error.to_string(),
            format!("BGG rejected the application token: {body}")
        );
        assert!(
            matches!(
                &error,
                Error::Unauthorized { message: Some(message), source }
                    if message == body && source.status() == Some(StatusCode::UNAUTHORIZED)
            ),
            "{error:?}"
        );
    }
}
