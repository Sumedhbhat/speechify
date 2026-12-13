#!/usr/bin/env bash
set -euo pipefail

source_dir=$1
dest=".build/perf-bin/$2"
exe="perf$3"

features=()
if [[ "$RUNNER_OS" != macOS ]] && { [[ "$source_dir" == . ]] || grep -q '^cpu-variants =' "$source_dir/packages/core/Cargo.toml"; }; then
  features=(--features speechify-core/cpu-variants)
fi

if [[ "$source_dir" == . ]]; then
  npx moon run perf:release -- "${features[@]}"
else
  (cd "$source_dir" && cargo build --release --locked -p speechify-perf --bin perf --target-dir ../../target "${features[@]}")
fi

mkdir -p "$dest"
if (( ${#features[@]} )); then
  runtime="$source_dir/.build/speech/cpu"
  for variant in x64 haswell; do
    if [[ ! -f "$runtime/libggml-cpu-$variant.so" && ! -f "$runtime/ggml-cpu-$variant.dll" ]]; then
      echo "Missing $variant CPU module in $runtime" >&2
      exit 1
    fi
  done
  cp "$runtime"/* "$dest/"
fi
cp "target/release/$exe" "$dest/"
