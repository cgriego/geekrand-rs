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
- **Coverage stays at 100%** of lines, functions and regions (`mise run coverage`). Test error paths too: each `?`
  is a region.
- **Tests never touch the network.** Use fixtures in `fixtures/` and `wiremock`. Tests that hit the
  real BGG API are `#[ignore]` and run only on request.
- **Secrets:** the BGG application token is read from the file at `BGG_APPLICATION_TOKEN_FILE`
  (default `/etc/secrets/bgg_application_token`; locally `.secrets/bgg_application_token`).
  Never read, print, log or commit it. Keep it in `secrecy::SecretString`.
- Be polite to BGG: limit concurrent requests and cache. Never write retry loops without backoff.

## Commands

Every check is a task in `mise.toml`; CI jobs, the git hook and the Stop hook run those tasks.
Add or change a check there, never inline in a workflow or hook. Tools and their versions live in `mise.toml`
too (`mise install`; checksums in `mise.lock`), never in a workflow.

```sh
mise run ci               # every check CI runs, in parallel, coverage included
mise run clippy ::: test  # several tasks by name; `mise tasks` lists them
mise run coverage         # fails below 100% of lines, functions and regions; HTML in target/coverage/html
mise run --force ci       # also reruns the tasks that skip when their sources are unchanged
```

The tasks that compile (clippy, test, doc, coverage) skip when nothing in `vars.rust_sources` changed since they
last passed. A new file cargo reads outside those paths belongs in that list.

CI annotates pull requests with findings where the tool supports it, and publishes the docs and the coverage
report to GitHub Pages from `main`. The Stop hook (`.claude/hooks/check.sh`) runs `mise run clippy ::: test` before
Claude finishes; both skip when nothing they build from changed. The pre-commit hook
(`.githooks/`) runs fmt, clippy and typos, plus each linter whose files are staged; enable it with
`git config core.hooksPath .githooks`.
