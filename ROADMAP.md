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
|---|---|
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
- **Queue every user at once:** send all collection requests up front so BGG queues them in parallel, then poll.
- **JSON output:** `--json` on the CLI and `Accept: application/json` on the web.
- **Politeness:** limit concurrent BGG requests with a semaphore, plus caching.

---

## Architecture

```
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

- **`bgg`** knows HTTP, XML, tokens, 202/backoff and BGG's error shapes. It exposes typed
  `Collection`, `CollectionItem`, `Thing` and `BggError`, and knows nothing about picking games.
- **`bgg-cli`** is for exercising the API directly and for capturing fixtures:
  `bgg collection cgriego --json`, `bgg thing 37111 --raw`.
- **`geekrand`** does the orchestration. It parses the username list, fetches users concurrently,
  merges and dedupes, picks a game, fetches details, works out "expands owned", and caches.
  It returns a front-end-neutral `Pick` / `PickOutcome`. It reaches BGG through a trait
  (`CollectionSource`), so tests use an in-memory fake.
- **Front ends** only parse input and render output.

Libraries use `thiserror` for typed errors; binaries use `anyhow`.

---

## Phases

### Phase 0: Foundation and guardrails
**Status:** built and passing locally (2026-12-11). Waiting on the GitHub repo and the first CI run.

- Workspace `Cargo.toml` (edition 2024) with shared `[workspace.dependencies]` and `[workspace.lints]`:
  `unsafe_code = "forbid"`, `clippy::all` denied, `clippy::pedantic` plus `unwrap_used`/`expect_used` warned.
  CI treats warnings as errors.
- `rust-toolchain.toml` pins the toolchain; `clippy.toml` allows `unwrap`/`expect` in tests.
- GitHub Actions: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo deny check`.
- Dependabot for `cargo` and `github-actions`. A pre-commit hook in `.githooks/` runs fmt and clippy.
- AI agent guardrails: `CLAUDE.md` holds the conventions. `.claude/settings.json` denies reading secrets,
  formats after edits, and has a Stop hook that blocks finishing while clippy or the tests fail.

### Phase 1: `bgg` models and parsing (offline)
- Fixtures: the 2013 collection and thing responses from the original, plus hand-written 202 "queued" and
  invalid-username `<errors>` bodies. Fresh captures (with `stats=1`) once a BGG token is available.
- `quick-xml` with the `serialize` feature, plus `serde` derives. Handle BGG quirks: attributes vs
  text nodes, `"Not Ranked"` in a numeric field, missing images, and 0 meaning "unknown".
- Model "unknown" as `Option<NonZeroU32>`, or a small enum, instead of 0.

### Phase 2: `bgg` config and secrets
- `Token::from_file(path)`: trims whitespace and returns a `SecretString`.
- The path comes from `BGG_TOKEN_FILE`, defaulting to `/etc/secrets/bgg_token`, where Render mounts secret files.
- The `BggError` enum, built with `thiserror`. A test checks that `Debug` output never contains the token.

### Phase 3: `bgg` HTTP client, 202 handling and backoff
- `BggClient { http: reqwest::Client, token, base_url }`, with a builder so tests can inject a base URL and timings.
- `async fn collection(&self, query: &CollectionQuery) -> Result<Collection, BggError>`
  and `async fn thing(&self, id) -> Result<Thing, BggError>`.
- **Retries:** on 202, 429 and 5xx, back off exponentially with a cap and jitter. Stop after a maximum
  number of attempts or a maximum total wait. Honour `Retry-After` when it's present.
- reqwest with `default-features = false` and `rustls-tls`: no OpenSSL, and a smaller image.
- **Tests:** `wiremock` scripts the server (202, 202, 200; 429 then 200; `<errors>`), and `tokio::time::pause()`
  makes backoff tests instant. One live test against the real BGG API is `#[ignore]`.

### Phase 4: `bgg-cli`
- `bgg collection <user> [--expansions] [--raw|--json]` and `bgg thing <id> [--raw|--json]`.
- Also the fixture-capture tool.

### Phase 5: `geekrand` core
- `Usernames::parse("a, b ,a")` (split, trim, dedupe, reject empty) as a validated newtype.
- `trait CollectionSource`, implemented for `BggClient` and for an in-memory fake in tests.
- Fetch users concurrently with a limit (`buffer_unordered`, or a `JoinSet` plus a `Semaphore`),
  merge them, and dedupe by id. Keep per-user failures and report partial results.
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
- Render's free tier has one instance and no persistence, so in-memory caching fits; no Memcached.

### Phase 8: `geekrand-web`
- `GET /` shows a form and, when `?username=` is set, the pick. `GET /healthz` is for Render.
- Shared state is `Arc<AppState>`, and an error type implements `IntoResponse`.
- Templates: `askama` or `maud`, to be decided in this phase.
- `tracing` + `tower-http` (`TraceLayer`, timeouts, compression), bind `0.0.0.0:$PORT`,
  and shut down gracefully on SIGTERM.
- Tests use `tower::ServiceExt::oneshot` with no real socket, plus the fake source.

### Phase 9: Docker and Render
- A multi-stage Dockerfile: `cargo-chef` caches dependency builds, the builder is `rust:<ver>-slim`,
  and the runtime is `gcr.io/distroless/cc-debian12:nonroot`. The target is an image of roughly 20–40 MB.
- On Render's free tier, the token is a Secret File named `bgg_token`, which lands at `/etc/secrets/bgg_token`.
  `PORT` is set by Render, and the health check path is `/healthz`.
- Add a `docker build` job to CI, and optionally publish the image to GHCR.

### Later
The improvements above, `cargo llvm-cov` coverage in CI, property tests (`proptest`) for the username parser
and formatting, and `cargo release` with a changelog.

---

## Decisions log

| # | Decision | Why |
|---|---|---|
| 1 | Separate `bgg` client crate from the `geekrand` core | The client is reusable and gets its own low-level CLI. The core stays independent of front ends. |
| 2 | `thiserror` in libraries, `anyhow` in binaries | Libraries expose matchable errors; apps just need context and a report. |
| 3 | `rustls`, not OpenSSL | No system libraries, a smaller image and simpler cross-builds. |
| 4 | RNG and data source injected into the core | Deterministic, offline tests. |
| 5 | CI and guardrails before features | Every later change gets fast, honest feedback. |
| 6 | First pass matches the original's options (include/exclude expansions only) | Reach parity first, then add filters. |
| 7 | Phase 1 starts from the 2013 fixtures plus hand-written 202 and `<errors>` fixtures | No BGG token yet. Fresh fixtures get captured with `bgg-cli` once there is one. |
