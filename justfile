# Every check CI runs is a recipe here; CI, the git hooks and the docs call these recipes rather than
# repeating the commands. Run `just ci` for all of them, or `just` to list them.

set shell := ["bash", "-euo", "pipefail", "-c"]

# In GitHub Actions, some tools switch to output that becomes pull request annotations.
github := env("GITHUB_ACTIONS", "false")

# List the recipes.
default:
    @just --list

# Run every check CI runs, coverage included.
ci: fmt clippy test doc deny shear coverage typos toml yaml dependabot markdown actionlint zizmor shellcheck

# Check Rust formatting.
[group('rust')]
fmt:
    cargo fmt --all --check

# Lint Rust code; warnings fail.
[group('rust')]
clippy:
    cargo clippy --workspace --all-targets --all-features --locked --quiet -- -D warnings

# Run the tests and doctests.
[group('rust')]
test:
    cargo test --workspace --all-features --locked

# Build the API docs; warnings such as broken intra-doc links fail.
[group('rust')]
doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked

# Check dependency advisories, licenses, bans and sources.
[group('rust')]
deny:
    cargo deny check

# Fail on dependencies that are declared but never used.
[group('rust')]
shear:
    cargo shear

# Measure test coverage, fail below 100%, and write an HTML report to target/coverage/html.
[group('rust')]
coverage:
    rustup component add llvm-tools 2>/dev/null
    cargo llvm-cov --workspace --all-features --locked --no-report
    cargo llvm-cov report --html --output-dir target/coverage
    cargo llvm-cov report --show-missing-lines \
        --fail-under-lines 100 --fail-under-functions 100 --fail-under-regions 100

# Run coverage, then open the HTML report.
[group('rust')]
coverage-open: coverage
    cargo llvm-cov report --open --output-dir target/coverage

# Print the coverage of the last `just coverage` run as a Markdown table.
[group('rust')]
coverage-summary:
    cargo llvm-cov report --json --summary-only | scripts/coverage-summary.sh

# Check spelling in code and docs.
[group('other')]
typos:
    typos {{ if github == "true" { "--format brief" } else { "" } }}

# Check TOML formatting and lint TOML.
[group('other')]
toml:
    RUST_LOG=warn taplo fmt --check --diff
    RUST_LOG=warn taplo lint

# Lint YAML; warnings fail.
[group('other')]
yaml:
    yamllint --strict {{ if github == "true" { "--format github" } else { "" } }} .

# Validate dependabot.yml against its schema.
[group('other')]
dependabot:
    check-jsonschema --builtin-schema vendor.dependabot .github/dependabot.yml

# Lint Markdown.
[group('other')]
markdown:
    markdownlint-cli2

# Lint GitHub Actions workflows.
[group('other')]
actionlint:
    actionlint

# Audit GitHub Actions workflows and Dependabot config for security problems. Online audits need GH_TOKEN.
[group('other')]
zizmor:
    zizmor {{ if github == "true" { "--format github" } else { "" } }} \
        {{ if env("GH_TOKEN", "") == "" { "--offline" } else { "" } }} .

# Lint every shell script.
[group('other')]
shellcheck:
    {{ if github == "true" { "SHELLCHECK_OPTS=--format=gcc" } else { "" } }} scripts/shellcheck.sh
