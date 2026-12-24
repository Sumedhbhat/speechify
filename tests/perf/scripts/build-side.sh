#!/usr/bin/env bash
set -euo pipefail

name="$1"
source="$2"
root="$PWD"
exe=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) exe=".exe" ;; esac
locked="--locked"
mkdir -p .build/perf .build/models

if [ "$source" != . ]; then
  mkdir -p "$source/.build" "$source/packages/ui"
  rm -rf "$source/.build/models" "$source/packages/ui/dist"
  ln -s "$root/.build/models" "$source/.build/models"
  cp -R packages/ui/dist "$source/packages/ui/dist"
  if [ "${OVERLAY:-}" = 1 ]; then
    rm -rf "$source/tests/harness" "$source/tests/fixtures" "$source/tests/perf" "$source/tests/perf-report"
    cp -R tests/harness tests/fixtures tests/perf tests/perf-report "$source/tests/"
    grep -q '"tests/perf"' "$source/Cargo.toml" ||
      sed -i.bak 's|"tests/e2e"\]|"tests/e2e", "tests/perf", "tests/perf-report"]|' "$source/Cargo.toml"
    locked=""
  fi
fi

(cd "$source" && CARGO_TARGET_DIR="$root/target" cargo build --release $locked -p speechify-perf --bin perf)
rm -rf ".build/perf/$name"
mkdir -p ".build/perf/$name"
cp "target/release/perf$exe" ".build/perf/$name/"
if [ -n "$exe" ]; then
  cp target/release/*.dll ".build/perf/$name/" 2>/dev/null || true
fi
