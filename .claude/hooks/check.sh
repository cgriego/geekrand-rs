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
command -v mise >/dev/null || { echo "check.sh: mise not on PATH; skipping" >&2; exit 0; }

# Both tasks skip themselves when no file they build from has changed since they last passed (see mise.toml).
if ! out=$(mise run clippy ::: test 2>&1); then
  printf 'clippy or the tests failed. Fix them before finishing:\n%s\n' "$out" >&2
  exit 2
fi
