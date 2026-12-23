#!/usr/bin/env bash
set -euo pipefail

name="$1"
source="$2"
root="$PWD"
exe=""
[ "${RUNNER_OS:-}" = Windows ] && exe=".exe"
locked="--locked"
mkdir -p .build/perf .build/models

if [ "$source" != . ]; then
  mkdir -p "$source/.build" "$source/packages/ui"
  rm -rf "$source/.build/models" "$source/packages/ui/dist"
  ln -s "$root/.build/models" "$source/.build/models"
  cp -R packages/ui/dist "$source/packages/ui/dist"
  if [ "${OVERLAY:-}" = 1 ]; then
    rm -rf "$source/tests/harness" "$source/tests/fixtures" "$source/tests/perf"
    cp -R tests/harness tests/fixtures tests/perf "$source/tests/"
    grep -q '"tests/perf"' "$source/Cargo.toml" || sed -i.bak 's|"tests/e2e"\]|"tests/e2e", "tests/perf"]|' "$source/Cargo.toml"
    locked=""
  fi
fi

(cd "$source" && CARGO_TARGET_DIR="$root/target" cargo build --release $locked -p speechify-perf --bin perf)
cp "target/release/perf$exe" ".build/perf/$name$exe"
