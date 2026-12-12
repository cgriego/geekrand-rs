# geekrand-rs

Pick a random board game from one or more BoardGameGeek collections. This is a Rust rewrite of
[geekrand](https://github.com/cgriego/geekrand) (Clojure, 2013).

Work in progress. See [ROADMAP.md](ROADMAP.md) for the roadmap.

## Development

Requires [rustup](https://rustup.rs). The toolchain version is pinned in `rust-toolchain.toml`
and installs automatically.

```sh
git config core.hooksPath .githooks   # once per clone: runs the checks below that apply to each commit

cargo fmt --all
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo deny check                      # cargo install cargo-deny --locked
```

The pre-commit hook and CI also lint the non-Rust files. The tools install with:

```sh
brew install actionlint zizmor typos-cli taplo yamllint check-jsonschema markdownlint-cli2 cargo-shear
```

Test coverage uses `cargo-llvm-cov` (`brew install cargo-llvm-cov` and `rustup component add llvm-tools`).
CI publishes the API docs and the coverage report to <https://cgriego.github.io/geekrand-rs/>.

`CLAUDE.md` lists every check command.

### BGG token

The BoardGameGeek XML API requires a registered application token. Put it in `.secrets/bgg_token`
(gitignored) and point `BGG_TOKEN_FILE` at it. In production it defaults to `/etc/secrets/bgg_token`.
