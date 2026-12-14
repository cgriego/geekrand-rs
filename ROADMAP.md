# geekrand-rs: Roadmap

A Rust rewrite of [geekrand](https://github.com/cgriego/geekrand), the 2013 Clojure app.
Given one or more BoardGameGeek usernames, it fetches their collections and picks a random game.

Each phase ships something runnable and ends with green CI. CI, linting and guardrails come first.

---

## The original (reference)

Read from `cgriego/geekrand@master`, last commit Aug 2015.

- `GET /?username=a,b&expansions=on`: a comma-separated list of usernames, trimmed and deduplicated.
- For each user, fetches `xmlapi2/collection?own=1&subtype=boardgame[&excludesubtype=boardgameexpansion]`.
  It fetches users in parallel (`pmap`) and merges the results with `distinct`.
- Picks one game at random, then fetches `xmlapi2/thing?id=…&stats=1` for details.
- Displays:
  - The name, linked to BGG, and a thumbnail.
  - Player count: `N Players` or `min-max Players`, hidden when it is 0.
  - Playing time: `N Minute(s)`, hidden when it is 0.
  - Minimum age: `N and Older`, hidden when it is 0.
  - BGG rank with an ordinal suffix (`1,234th on BGG`), hidden when the game is "Not Ranked".
  - **"Expands X, Y, and Z"**, listing only the base games that are in the combined collection(s).
- Shows "You don't have any games!" when the collection is empty.
- The home page has example usernames.
- Collections are cached in Memcached (MemCachier on Heroku), with a TTL meant to scale with collection size.

### Bugs and gaps to fix

| Original behaviour | Rewrite |
| --- | --- |
| **No 202 handling.** BGG answers "queued" with 202. clj-http returns that body, it parses to zero items, and the user sees "You don't have any games!" | Retry with backoff until 200, and surface a clear error if it never arrives. |
| **The cache TTL is always 5 minutes.** `(- 25 count)` is backwards, and `(< x)` with one argument is always `true`, so the intended size-scaled TTL never applies. | The TTL is a pure, unit-tested function. |
| An invalid username returns HTTP 200 with an `<errors>` body, which parses as an empty collection. | A typed `UnknownUser` error that names the username. |
| If one of several usernames fails, the whole page fails. | Partial results: pick from the users that worked and list the failures. |
| `distinct` dedupes whole records, so the same game can appear twice if its image or thumbnail differs between users. | Dedupe by `objectid`. |
| `random-games` calls `multi-user-games` with the wrong number of arguments (dead code). | Caught at compile time. |
| The test file is the untouched Luminus "guestbook" template, so it would fail. | Tests from day one, enforced by CI. |
| `http://www.boardgamegeek.com`, unauthenticated. | `https://boardgamegeek.com` with a bearer application token. |

### Later improvements (after feature parity)

- **Filters:** player count, maximum play time, minimum rating, and unplayed only (`numplays == 0`).
  The collection endpoint with `stats=1` already returns the data, so filtering needs no extra API calls.
- **Reroll without repeats:** a seedable RNG and a skip list. A seed also gives permalinks to a pick (`?seed=…`).
- **Show the pick's owner** when several usernames are combined.
- **Queue every user before polling:** send each user's first collection request (still rate-limited) so BGG
  queues them all, then poll, rather than waiting for one user's collection before requesting the next.
- **JSON output:** `--json` on the CLI and `Accept: application/json` on the web.
- **Batch thing lookups:** `thing` accepts up to 20 ids per request.
- **Multi-lingual names:** show a game's title in the viewer's language. BGG's alternate `<name>` elements
  carry no language, so this likely needs `versions=1` (versions are linked to languages). Check against
  real responses first.

---

## BGG API constraints

From [BGG XML API2](https://boardgamegeek.com/wiki/page/BGG_XML_API2),
[Using the XML API](https://boardgamegeek.com/using_the_xml_api) (version date 2025-07-02) and the
[XML API Terms of Use](https://boardgamegeek.com/wiki/page/XML_API_Terms_of_Use), read 2026-12-12.

- **Host:** `https://boardgamegeek.com/xmlapi2/`. Not `www`, which "may interfere with request authorization".
- **Auth:** a registered application and `Authorization: Bearer <token>` on every request. Without a token
  the API returns **401**, verified with an unauthenticated `thing` request on 2026-12-12. Approval can take a week or more.
- **Rate limit:** requests that come too often get **500 or 503**. "A 5-second wait between requests seems to suffice."
  Requests should come from the server, with results cached and the number of requests kept to a minimum.
- **Collection:** **202** means the request is queued; retry with a delay until the status isn't 202.
  `subtype=boardgame` also returns expansions, labelled `boardgame`, and `excludesubtype=boardgameexpansion`
  removes them. `stats=1` adds rating and ranking info. The docs don't describe the response XML or the error bodies.
- **Thing:** up to 20 ids per request. `stats=1` adds ranks and ratings.
- **Terms:**
  - The license is non-commercial only and BGG can revoke it.
  - Credit BoardGameGeek by name, and show the "Powered by BGG" logo, linked to BGG, in public-facing uses.
  - Don't modify the data.
  - Don't use it to train AI or LLM systems.
  - Usage must not interfere with BGG's servers.
- API2 is labelled BETA and "in flux".

---

## Architecture

```text
geekrand-rs/
├── Cargo.toml                 # [workspace], [workspace.dependencies], [workspace.lints]
├── rust-toolchain.toml        # pinned toolchain
├── crates/
│   ├── bgg/                   # lib: BGG XML API2 client
│   ├── bgg-cli/               # bin `bgg`: thin CLI over the client (collection, thing, --raw/--json)
│   ├── geekrand/              # lib: core domain logic, independent of front end
│   ├── geekrand-cli/          # bin `geekrand`
│   └── geekrand-web/          # bin `geekrand-web` (axum)
├── fixtures/                  # captured BGG XML responses, shared by tests
├── .github/workflows/ci.yml
└── Dockerfile
```

Dependencies point one way only: `bgg-cli → bgg ← geekrand ← {geekrand-cli, geekrand-web}`.

- **`bgg`** knows HTTP, XML, tokens, rate limiting, 202/backoff and BGG's error shapes. It exposes typed
  `Collection`, `CollectionItem`, `Thing` and `Error`, and knows nothing about picking games.
- **`bgg-cli`** is for exercising the API directly and for capturing fixtures:
  `bgg collection cgriego --json`, `bgg thing 37111 --raw`.
- **`geekrand`** does the orchestration. It parses the username list, fetches each user's collection
  through the client's rate limiter, merges and dedupes, picks a game, fetches details, works out "expands owned", and caches.
  It returns a front-end-neutral `Pick` / `PickOutcome`. It reaches BGG through a trait
  (`CollectionSource`), so tests use an in-memory fake.
- **Front ends** only parse input and render output.

Libraries use `thiserror` for typed errors; binaries use `anyhow`.

---

## Phases

### Phase 0: Foundation and guardrails

**Status:** done (2026-12-12). CI green on the first push.

- Workspace `Cargo.toml` (edition 2024) with shared `[workspace.dependencies]` and `[workspace.lints]`:
  `unsafe_code = "forbid"`, `clippy::all` denied, `clippy::pedantic` plus `unwrap_used`/`expect_used` warned.
  CI treats warnings as errors.
- `rust-toolchain.toml` pins the toolchain; `clippy.toml` allows `unwrap`/`expect` in tests.
- GitHub Actions: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo deny check`.
- Dependabot for `cargo` and `github-actions`. A pre-commit hook in `.githooks/` runs fmt and clippy.
- AI agent guardrails: `CLAUDE.md` holds the conventions. `.claude/settings.json` denies reading secrets,
  formats after edits, and has a Stop hook that blocks finishing while clippy or the tests fail.

### Phase 1: `bgg` models and parsing (offline)

**Status:** in progress. Collection and thing parsing and `<errors>` handling are done; fresh fixtures wait on the token.

- Fixtures: the 2013 collection and thing responses from the original. Fresh captures (with `stats=1`) once
  the BGG application is approved, trimmed to a few dozen items.
- The 202 and error bodies aren't documented, so the parser doesn't depend on their wording.
  A body whose root is `<errors>` becomes `Error::Api` with each `<message>`; anything else unexpected is
  `Error::Parse`. Example bodies in tests are marked provisional until real ones are captured.
- `quick-xml` with the `serialize` feature, plus `serde` derives. Handle BGG quirks: attributes vs
  text nodes, `"Not Ranked"` in a numeric field, missing images, and 0 meaning "unknown".
- Model "unknown" as `None` instead of 0 (see decision 10).

### Phase 2: `bgg` config and secrets

**Status:** done (2026-12-13).

- `ApplicationToken`, named for BGG's "application tokens", wraps a `SecretString`: its `Debug` output shows
  `[REDACTED]`, and reading it takes an explicit `expose_secret()`.
- `ApplicationToken::from_file(path)` trims surrounding whitespace. An unreadable file is
  `Error::ApplicationTokenFile`, with the `io::Error` as its source, and a blank one is
  `Error::BlankApplicationToken`, so a token is never empty.
- `ApplicationToken::from_env()` reads the file `BGG_APPLICATION_TOKEN_FILE` names, defaulting to
  `/etc/secrets/bgg_application_token`, where Render mounts secret files. An empty value counts as unset.
- Tests can't set the variable (`std::env::set_var` is `unsafe`), so the path logic is a function of the
  variable's value, tested directly.

### Phase 3: `bgg` HTTP client, 202 handling and backoff

**Status:** in progress. `ThingQuery`, `BggClient::thing`, `CollectionQuery` (username, the yes-or-no filters,
`wishlistpriority`, `subtype`, `excludesubtype` and `stats` so far), `BggClient::collection` (no 202 polling yet),
`Error::Unauthorized`, the rate limiter and its queue depth, the per-attempt timeout with `Error::Timeout`, and
retries of timeouts and `Error::Unavailable` with exponential backoff are done. `Error::Unavailable` keeps BGG's
`Retry-After`; a retry waits at least that long, and one past the cap returns at once. Next: `CollectionQuery`'s
other options (the rating and play-count ranges, `modifiedsince` and the rest), then 202 polling; jitter waits on
the live request interval.

- `BggClient { http, application_token, base_url, rate_limiter, attempt_timeout, retry_policy }`. `with_base_url`
  points it at a test server; tests in the crate set timings through its private fields, so callers get no knobs
  that make it less polite.
- `async fn collection(&self, query: &CollectionQuery) -> Result<Collection, Error>`
  and `async fn thing(&self, query: &ThingQuery) -> Result<Vec<Thing>, Error>`. A `ThingQuery` holds
  1 to 20 distinct ids and BGG's options, such as `stats`, off unless the caller asks. A `CollectionQuery` holds
  a username that isn't blank (`Error::BlankUsername`, so a blank one costs no request) and BGG's filters, such
  as `own`, `subtype`, `excludesubtype` and `stats`, unset unless the caller asks. BGG's yes-or-no collection
  filters (`own`, `played`, `wishlist` and the rest) take a `CollectionFilter`: `Any` (left out, the default),
  `Only` (`1`) or `Excluded` (`0`). Other endpoints' `=1` options are plain on/off, so they stay `bool`.
  `wishlistpriority` takes a `WishlistPriority`, one variant per BGG label (`MustHave` is 1, `DontBuyThis` is 5), so
  only 1 to 5 can be sent.
  `subtype` and `excludesubtype` take a `ThingType`, one variant per BGG name (`boardgame`, `boardgameexpansion`
  and so on), which `thing`'s `type` option takes too. Responses use it as well (`Thing::thing_type`): a name the
  crate doesn't know is kept as `ThingType::Unrecognized`. Parsing a name (`FromStr`) is the one way to build one:
  a name the crate knows gives its variant, so each name has one value, and any other name, such as a type BGG
  added since, is sent as it is. A blank name is `Error::BlankThingType`, and a thing whose `type` is missing or
  blank is a parse error, not `Unrecognized`.
- **Rate limiting:** one limiter shared by every request from the client starts each request at least
  `BggClient::REQUEST_INTERVAL` (5 seconds) after the one before, in the order they asked. Callers can't change
  the interval or bypass it; tests in the crate set a shorter one. A caller that gives up, such as one cut off by
  `tokio::time::timeout`, frees its slot for the next. The 5 seconds is a starting value from the community-edited
  BGG XML API2 wiki page, which says a 5-second wait between requests seems to avoid throttling. BGG's official
  "Using the XML API" page gives no figure: usage limits are still being decided and may depend on the license.
  Once the application is approved, check its Usage page at boardgamegeek.com/applications and tune the interval
  with the live test.
- **Queue depth:** the limiter counts waiting callers, with a guard that a caller who gives up also releases.
  `BggClient::waiting_request_count` and `BggClient::estimated_wait` (time to the next slot, plus one interval per
  caller ahead) let a front end decide before it queues.
- **202 polling:** "queued" isn't an error. Polls go through their own shared limiter, with an interval shorter
  than `REQUEST_INTERVAL` (BGG gives no figure; tune it against the live API), steady, with no growth or jitter.
  After a maximum total wait, `Error::StillQueued`.
- **Retries:** on timed-out attempts and `Error::Unavailable`, back off exponentially with a cap, up to a maximum
  number of attempts: `BggClient::MAX_ATTEMPTS` (4), waiting `FIRST_RETRY_DELAY` (5 seconds) before the
  first retry and doubling up to `MAX_RETRY_DELAY` (60 seconds). `RetryPolicy::delay_after` returns `None` after the
  last attempt, so there's no retry without a delay. Each retry then waits its turn at the rate limiter; the
  backoff itself sleeps outside the queue. After the last attempt the caller gets that attempt's error. No jitter
  yet: the rate limiter already spaces every attempt, so retries can't reach BGG together. Add it if the live
  request interval turns out much shorter than 5 seconds, or requests come from more than one process. 429, 500
  and 503 become `Error::Unavailable`, with the status and the `Retry-After` in seconds, if any (the HTTP-date
  form is ignored). A 500 counts whether or not it has a `Retry-After`: BGG can answer 500 under too much load,
  and the wiki says it throttles with 500 or 503. A `Retry-After` is a minimum wait; one longer than the cap
  returns `Error::Unavailable` at once, never clamped to retry sooner than asked. BGG's docs mention neither 429
  nor `Retry-After`; both are handled as standard HTTP.
- **Timeouts:** reqwest sets none by default, so a server that stalls mid-response would hang the request
  forever. Each request has `BggClient::ATTEMPT_TIMEOUT` (30 seconds) from connecting until the whole body has
  arrived; time waiting for the rate limiter doesn't count. A timeout is `Error::Timeout`, with the time allowed
  and the HTTP error as its source; `Error::Http` has no `From`, so no `?` can turn a timeout into it. Tests set a
  shorter one. Callers with a deadline wrap the call in `tokio::time::timeout`.
- **401** becomes `Error::Unauthorized`, keeping the body as its message and the HTTP error as its source. BGG
  sends a message when the application token is missing and none when it is invalid. It's never retried.
- reqwest with `default-features = false` and only its `rustls` and `query` features: no OpenSSL, and a
  smaller image. (In reqwest 0.13, rustls is the default TLS and the feature is named `rustls`.)
- **Tests:** `wiremock` scripts the server (202, 202, 200; 503 then 200; 401; `<errors>`), and
  `tokio::time::pause()` makes timing tests instant where they do no I/O. Tests that talk to a server use
  real time with short intervals: a paused clock jumps ahead to hyper's timers while waiting on the socket.
  One live test against the real BGG API is `#[ignore]`. It answers what the docs leave open:
  - the request interval BGG tolerates (see **Rate limiting**);
  - what BGG sends when it throttles: the status, and whether it sets `Retry-After`;
  - whether BGG accepts a list of ids with the comma encoded as `%2C`, as reqwest's query encoding sends it;
  - whether `/collection` takes a comma-separated list in `subtype` and `excludesubtype`. The wiki documents one
    value for each, while `/thing`'s `type` takes a list; if it does, `CollectionQuery` takes lists too.

### Phase 4: `bgg-cli`

- `bgg collection <user> [--expansions] [--raw|--json]` and `bgg thing <id> [--raw|--json]`.
- Also the fixture-capture tool.

### Phase 5: `geekrand` core

- `Usernames::parse("a, b ,a")` (split, trim, dedupe, reject empty) as a validated newtype.
- `trait CollectionSource`, implemented for `BggClient` and for an in-memory fake in tests.
- Fetch each user's collection through the client's rate limiter, one request at a time, then merge them
  and dedupe by id. Keep per-user failures and report partial results.
- Include/exclude expansions, matching the original. More filters come after parity.
- `pick(&games, &mut impl Rng)` takes the RNG as a parameter, so tests are deterministic.
- `details_for(pick)` returns `Thing` details plus `expands_owned`.
- Tested formatting helpers: ordinal suffixes, player-range text and list joining ("A, B, and C").

### Phase 6: `geekrand-cli`

- `geekrand cgriego,aldie [--expansions] [--json]`
- Prints the pick, its details and any per-user warnings. Snapshot tests with `insta`.

### Phase 7: Caching (in `geekrand`)

- An in-process `moka` async cache keyed by `(username, expansions)`, with a size-scaled TTL.
  The original's intent, fixed, as a pure tested function.
- Render's free tier: a web service spins down after 15 minutes without traffic, losing its memory and disk, and
  free Postgres expires after 30 days. A free Render Key Value (Valkey) instance is in memory only and can be
  restarted at any time, but it outlives web-service spin-downs and could be shared by several instances.
  Start with moka; keep the cache behind a trait so Key Value can be added later as a second tier.
- With requests spaced about 5 seconds apart, the cache is what keeps repeat picks fast.

### Phase 8: `geekrand-web`

- `GET /` shows a form and, when `?username=` is set, the pick. `GET /healthz` is for Render.
- Shared state is `Arc<AppState>`, and an error type implements `IntoResponse`.
- Collections that aren't cached are fetched in the background (a spawned task holding the shared client), and the
  page answers at once, with the limiter's estimated wait, and refreshes until they're cached. Requests for
  the same user share one fetch (moka's `try_get_with`).
- Templates: `askama` or `maud`, to be decided in this phase.
- Credit BoardGameGeek by name and show the "Powered by BGG" logo linked to BGG, as the terms of use require.
- `tracing` + `tower-http` (`TraceLayer`, timeouts, compression), bind `0.0.0.0:$PORT`,
  and shut down gracefully on SIGTERM.
- Tests use `tower::ServiceExt::oneshot` with no real socket, plus the fake source.

### Phase 9: Docker and Render

- A multi-stage Dockerfile: `cargo-chef` caches dependency builds, the builder is `rust:<ver>-slim`,
  and the runtime is `gcr.io/distroless/cc-debian12:nonroot`. The target is an image of roughly 20–40 MB.
- On Render's free tier, the application token is a Secret File named `bgg_application_token`, which lands at
  `/etc/secrets/bgg_application_token`. `PORT` is set by Render, and the health check path is `/healthz`.
- Add a `docker build` job to CI, and optionally publish the image to GHCR.

### Later

The improvements above, `cargo llvm-cov` coverage in CI, property tests (`proptest`) for the username parser
and formatting, and `cargo release` with a changelog.

---

## Decisions log

| # | Decision | Why |
| --- | --- | --- |
| 1 | Separate `bgg` client crate from the `geekrand` core | The client is reusable and gets its own low-level CLI. The core stays independent of front ends. |
| 2 | `thiserror` in libraries, `anyhow` in binaries | Libraries expose matchable errors; apps just need context and a report. |
| 3 | `rustls`, not OpenSSL | No system libraries, a smaller image and simpler cross-builds. |
| 4 | RNG and data source injected into the core | Deterministic, offline tests. |
| 5 | CI and guardrails before features | Every later change gets fast, honest feedback. |
| 6 | First pass matches the original's options (include/exclude expansions only) | Reach parity first, then add filters. |
| 7 | Phase 1 starts from the 2013 fixtures; 202 handling keys on the status code and error handling on the `<errors>` root element | No token yet, and the docs don't show those bodies. Fresh fixtures get captured with `bgg-cli` once there is a token. |
| 8 | One shared rate limiter (about 5 s between requests) instead of concurrent fetching | The BGG docs say 500/503 means too many requests and recommend a 5-second wait. |
| 9 | A registered application token is required | Docs require registration for server use; an unauthenticated request returns 401. Applied 2026-12-12. |
| 10 | BGG's 0-for-unknown becomes `None`, and numbers that can't be 0 use `NonZero` types (`Option<NonZeroU32>`) | `Some(0)` can't be represented, so no caller can see BGG's "unknown" as a real 0. Counts where 0 is real data (plays) stay plain integers. |
| 11 | Every check is a mise task; its tools are pinned in `mise.toml`, with checksums and dependency trees in `mise.lock` | Local runs, the hooks and CI run the same commands with the same verified tools, and one tool manages the toolchain, the tools and the tasks. |
| 12 | `bgg` reads `BGG_APPLICATION_TOKEN_FILE` itself, with the Render default | Every front end finds the token the same way without repeating the variable and the default; `from_file` stays for callers that choose their own path. |
| 13 | Each `bgg` request takes a query type with BGG's own options (`ThingQuery`, `CollectionQuery`), defaulting as BGG does | The client stays faithful to the API; which options `geekrand` needs, such as `stats`, is its own choice, made where it caches. |
| 14 | The rate limit spaces the starts of requests, per client, and only the crate can change it | Simple and fair: one lock queues callers in order. A slow response doesn't delay the next start, and no caller can make the client less polite. |
| 15 | A caller that gives up frees its limiter slot; slots aren't booked ahead | BGG requests are the scarce resource, and booking wastes the slot of every caller that gives up. Queue depth and the estimated wait come from counting waiting callers instead. |
| 16 | 202 polls have their own, shorter interval | A poll checks on work BGG has already accepted; waiting the full request interval behind new requests would slow every collection. |
| 17 | `Retry-After` is a minimum, and one past the cap fails at once | Clamping it would retry sooner than the server asked; the caller decides what to do with a long wait. |
| 18 | `geekrand-web` fetches uncached collections in the background, and the page refreshes until they're cached | A pick for several uncached users takes far longer than a web request should, with requests 5 seconds apart and 202 polling. |
| 19 | One per-attempt timeout, no separate connect timeout | The attempt timeout already runs from connecting, so a host that never answers still fails in bounded time. A connect timeout would need `reqwest::Client::builder()`, which can fail, and can't be tested without the network. |
| 20 | A retry sleeps its backoff outside the rate limiter's queue, then queues like any request | A caller backing off holds no slot, so others' requests go ahead; the retry still keeps the interval from every other request. |
| 21 | 429, 500 and 503 are `Error::Unavailable`, with any `Retry-After`; no separate `Throttled` | `reqwest::Error` drops headers, so the `Retry-After` has to travel in the error. One variant says "BGG can't serve this now, try later" whether retries ran out or BGG asked for a wait past the cap; `retry_after` tells the two apart. A 500 counts with or without `Retry-After`: under load it may well work later. |
| 22 | One `ThingType` for requests and responses; names it doesn't know are `Unrecognized`, built only by parsing a name (`FromStr`) | BGG uses the same names both ways, so one type keeps the crate faithful. Keeping the unrecognized name loses nothing, and callers can ask for a type BGG added before the crate knows it. The private constructor keeps each name to one value: a known name always gives its variant. A blank name is an error rather than an unrecognized type, so a missing or blank type stays separate from an unrecognized one. |
