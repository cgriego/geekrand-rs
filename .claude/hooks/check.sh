#!/usr/bin/env bash
# Claude Code Stop hook: Claude may not finish a turn while clippy or the tests fail.
# Exit code 2 sends stderr back to Claude as feedback and keeps it working.
set -uo pipefail

input=$(cat)

# If Claude is already continuing because this hook blocked it once, let it stop,
# so a failure it can't fix doesn't loop forever. It still has to report the failure.
if printf '%s' "$input" | grep -Eq '"stop_hook_active"[[:space:]]*:[[:space:]]*true'; then
  exit 0
fi

cd "${CLAUDE_PROJECT_DIR:-.}" || exit 0
command -v cargo >/dev/null || { echo "check.sh: cargo not on PATH; skipping" >&2; exit 0; }

if ! out=$(cargo clippy --workspace --all-targets --all-features --quiet -- -D warnings 2>&1); then
  printf 'cargo clippy failed. Fix it before finishing:\n%s\n' "$out" >&2
  exit 2
fi

if ! out=$(cargo test --workspace --all-features --quiet 2>&1); then
  printf 'cargo test failed. Fix it before finishing:\n%s\n' "$out" >&2
  exit 2
fi
