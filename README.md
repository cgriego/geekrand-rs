# geekrand-rs

Pick a random board game from one or more BoardGameGeek collections. This is a Rust rewrite of
[geekrand](https://github.com/cgriego/geekrand) (Clojure, 2013).

Work in progress. See [ROADMAP.md](ROADMAP.md) for the roadmap.

## Development

Requires [rustup](https://rustup.rs). The toolchain version is pinned in `rust-toolchain.toml`
and installs automatically.

```sh
git config core.hooksPath .githooks   # once per clone: fmt, clippy, actionlint and shellcheck before each commit
cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo deny check                      # cargo install cargo-deny --locked
actionlint                            # brew install actionlint (installs shellcheck too)
scripts/shellcheck.sh
```

### BGG token

The BoardGameGeek XML API requires a registered application token. Put it in `.secrets/bgg_token`
(gitignored) and point `BGG_TOKEN_FILE` at it. In production it defaults to `/etc/secrets/bgg_token`.
