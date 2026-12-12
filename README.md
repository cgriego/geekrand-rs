# geekrand-rs

Pick a random board game from one or more BoardGameGeek collections. This is a Rust rewrite of
[geekrand](https://github.com/cgriego/geekrand) (Clojure, 2013).

Work in progress. See [ROADMAP.md](ROADMAP.md) for the roadmap.

## Development

```sh
brew install mise rustup              # the tool and toolchain managers (or see mise.jdx.dev and rustup.rs)
mise trust && mise install            # every check's tool, at the versions in mise.toml
git config core.hooksPath .githooks   # once per clone: runs the checks that apply to each commit
just                                  # lists the checks
just ci                               # runs every check CI runs, test coverage included
just coverage-open                    # runs coverage and opens the HTML report
```

The commands assume mise is [activated](https://mise.jdx.dev/getting-started.html#activate-mise) in your shell;
otherwise prefix them with `mise exec --`. CI installs the same versions, checked against the checksums in
`mise.lock`. `mise outdated` lists newer releases; `mise upgrade --bump` moves to them and updates the lockfile.
The Rust toolchain version is pinned in `rust-toolchain.toml` and installs automatically.
CI publishes the API docs and the coverage report to <https://cgriego.github.io/geekrand-rs/>.

### BGG token

The BoardGameGeek XML API requires a registered application token. Put it in `.secrets/bgg_token`
(gitignored) and point `BGG_TOKEN_FILE` at it. In production it defaults to `/etc/secrets/bgg_token`.
