#!/bin/sh
# Turns `cargo llvm-cov report --json --summary-only` (read from stdin) into a Markdown table,
# for the CI job summary. Paths are shown relative to the current directory.
set -eu

jq -r --arg root "$(pwd)/" '
  def pct: if .count == 0 then "-" else "\((.percent * 10 | round) / 10)%" end;
  def row($name): "| \($name) | \(.lines | pct) | \(.functions | pct) | \(.regions | pct) |";
  .data[0] as $data
  | "| File | Lines | Functions | Regions |",
    "| --- | ---: | ---: | ---: |",
    ($data.files[] | (.filename | ltrimstr($root)) as $file | .summary | row("`\($file)`")),
    ($data.totals | row("**Total**"))
'
