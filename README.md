# geekrand-rs

Pick a random board game from one or more BoardGameGeek collections. This is a Rust rewrite of
[geekrand](https://github.com/cgriego/geekrand) (Clojure, 2013).

Work in progress. See [ROADMAP.md](ROADMAP.md) for the roadmap.

## Development

```sh
brew bundle                           # the toolchain manager and every check's tool (see Brewfile)
git config core.hooksPath .githooks   # once per clone: runs the checks that apply to each commit
just                                  # lists the checks
just ci                               # runs every check CI runs, test coverage included
just coverage-open                    # runs coverage and opens the HTML report
```

The Rust toolchain version is pinned in `rust-toolchain.toml` and installs automatically.
CI publishes the API docs and the coverage report to <https://cgriego.github.io/geekrand-rs/>.

### BGG token

The BoardGameGeek XML API requires a registered application token. Put it in `.secrets/bgg_token`
(gitignored) and point `BGG_TOKEN_FILE` at it. In production it defaults to `/etc/secrets/bgg_token`.
