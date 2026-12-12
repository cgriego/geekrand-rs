# geekrand-rs

A Rust rewrite of geekrand (the original is Clojure, from 2013): pick a random board game from
one or more BoardGameGeek collections. See `ROADMAP.md` for the phases and the decisions log, and keep
it current: tick off phases and add rows to the decisions log.

## Architecture (dependencies flow one way)

`bgg-cli → bgg ← geekrand ← {geekrand-cli, geekrand-web}`

- `crates/bgg`: BGG XML API2 client (HTTP, XML, token, 202/backoff, BGG errors). No geekrand logic.
- `crates/geekrand`: core domain (usernames, merge and dedupe, pick, details, cache). No HTTP framework, no CLI.
- Front ends only parse input and render output.
- Libraries use `thiserror`; binaries use `anyhow`.
- Every dependency version goes in the root `[workspace.dependencies]`.
- Prefer small diffs that compile and pass at each step.

## Rules

- **Never weaken the lints.** No `#[allow(...)]` without a comment saying why. Never edit the
  `[workspace.lints]` tables or `clippy.toml` to quiet a warning without asking.
- **No `unwrap()`/`expect()`/`panic!` in non-test code** unless an invariant makes it impossible;
  then use `expect("why this can't fail")`.
- **No `unsafe`** (it's forbidden by the lints).
- **Tests never touch the network.** Use fixtures in `fixtures/` and `wiremock`. Tests that hit the
  real BGG API are `#[ignore]` and run only on request.
- **Secrets:** the BGG token is read from the file at `BGG_TOKEN_FILE` (default `/etc/secrets/bgg_token`;
  locally `.secrets/bgg_token`). Never read, print, log or commit it. Keep it in `secrecy::SecretString`.
- Be polite to BGG: limit concurrent requests and cache. Never write retry loops without backoff.

## Commands

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo deny check
actionlint
scripts/shellcheck.sh
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps
```

CI runs all of these and publishes the docs to GitHub Pages from `main`. A Stop hook (`.claude/hooks/check.sh`) runs clippy and the tests before Claude finishes.
A pre-commit hook (`.githooks/`) runs fmt, clippy, actionlint and shellcheck; enable it with `git config core.hooksPath .githooks`.
