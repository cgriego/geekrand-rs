#!/bin/sh
# Runs shellcheck on every shell script in the repository, found by its shebang line.
# POSIX sh so it also runs in CI's koalaman/shellcheck-alpine image (busybox, no git).
set -eu

find . \( -path ./.git -o -path ./target \) -prune -o -type f -print |
  while IFS= read -r file; do
    if head -n 1 "$file" | grep -Eq '^#!(/usr/bin/env |/bin/)(ba|da|k)?sh'; then
      printf '%s\n' "$file"
    fi
  done |
  tr '\n' '\0' |
  xargs -0 shellcheck
