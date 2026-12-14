# geekrand-rs

Pick a random board game from one or more BoardGameGeek collections. This is a Rust rewrite of
[geekrand](https://github.com/cgriego/geekrand) (Clojure, 2013).

Work in progress. See [ROADMAP.md](ROADMAP.md) for the roadmap.

## Development

```sh
brew install mise                    # installs mise (other platforms: mise.jdx.dev)
mise trust && mise install           # installs the Rust toolchain and every check's tool
git config core.hooksPath .githooks  # once per clone: runs the checks that apply to each commit
mise tasks                           # lists the checks
mise run ci                          # runs every check CI runs, in parallel, test coverage included
mise run coverage-open               # measures coverage and opens the HTML report, even below 100%
```

Every check is a task in `mise.toml`, and CI runs the same tasks. mise installs the Rust toolchain that
`rust-toolchain.toml` pins and the other tools at the versions in `mise.toml`, checked against the checksums in
`mise.lock`. `mise outdated` lists newer tool releases; `mise upgrade --bump` moves to them and updates the lockfile.

The tasks that compile skip when no file they build from has changed since they last passed;
`mise run --force` runs them anyway.

CI publishes the API docs and the coverage report to <https://cgriego.github.io/geekrand-rs/>.

### BGG application token

The BoardGameGeek XML API requires a registered application token. Put it in
`.secrets/bgg_application_token` (gitignored). `mise.toml` points `BGG_APPLICATION_TOKEN_FILE` at it for
`mise run` tasks and shells where mise is activated. In production it defaults to `/etc/secrets/bgg_application_token`.
