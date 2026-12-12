#!/usr/bin/env bash
# Claude Code Stop hook: Claude may not finish a turn while clippy or the tests fail.
# Exit code 2 sends stderr back to Claude as feedback and keeps it working.
set -uo pipefail

input=$(cat)

# If Claude is already continuing because this hook blocked it once, let it stop,
# so a failure it can't fix doesn't loop forever. It still has to report the failure.
if grep -Eq '"stop_hook_active"[[:space:]]*:[[:space:]]*true' <<<"$input"; then
  exit 0
fi

cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
command -v just >/dev/null || { echo "check.sh: just not on PATH (brew bundle); skipping" >&2; exit 0; }

# Skip when no file that affects the build or the tests has changed since the last passing run.
# The fingerprint hashes the content of those files, tracked or not, so commits alone don't count.
stamp=target/.stop-hook-fingerprint
fingerprint=$(
  git ls-files -z --cached --others --exclude-standard -- \
    '*.rs' '*Cargo.toml' Cargo.lock clippy.toml rust-toolchain.toml justfile fixtures |
    xargs -0 shasum 2>/dev/null | shasum | cut -d ' ' -f 1
)
if [[ -f $stamp && $(<"$stamp") == "$fingerprint" ]]; then
  exit 0
fi

if ! out=$(just clippy test 2>&1); then
  printf 'clippy or the tests failed. Fix them before finishing:\n%s\n' "$out" >&2
  exit 2
fi

mkdir -p target && printf '%s\n' "$fingerprint" >"$stamp"
