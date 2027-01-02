#!/usr/bin/env bash
set -euo pipefail

rounds="$1"
base="${2:-}"
exe=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) exe=".exe" ;; esac
out=.build/perf
rm -f "$out/unchanged" "$out/readings.jsonl"
mkdir -p "$out"

if [ -n "$base" ] && git diff --quiet "$base" -- crates apps Cargo.toml Cargo.lock rust-toolchain.toml .cargo; then
  echo "No production code changed since $base, so nothing is measured."
  touch "$out/unchanged"
  exit 0
fi

npx moon run ui:build
tests/perf/scripts/build-side.sh head .
sides=()
models=shared
if [ -n "$base" ]; then
  checkout="${RUNNER_TEMP:-${TMPDIR:-/tmp}}/speechify-perf-base"
  git worktree remove --force "$checkout" 2>/dev/null || rm -rf "$checkout"
  git worktree add --detach "$checkout" "$base"
  git diff --quiet "$base" -- crates/core/model.json || models=separate
  if OVERLAY=1 tests/perf/scripts/build-side.sh base "$checkout"; then
    sides+=(--side "base=$out/base/perf$exe")
  else
    echo "::warning::$base doesn't build with this branch's harness, so only this branch is measured."
  fi
fi
sides+=(--side "head=$out/head/perf$exe")

"$out/head/perf$exe" measure "${sides[@]}" --rounds "$rounds" --warm-up 2 --models "$models" \
  --scratch "${RUNNER_TEMP:-$out}/perf-scratch" --out "$out/readings.jsonl"
