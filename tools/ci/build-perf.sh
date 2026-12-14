#!/usr/bin/env bash
set -euo pipefail

source_dir=$1
dest=".build/perf-bin/$2"
exe="perf$3"

build_perf() {
  if [[ "$source_dir" == . ]]; then
    npx moon run perf:release -- "$@"
  else
    (cd "$source_dir" && cargo build --release --locked -p speechify-perf --bin perf --target-dir ../../target "$@")
  fi
}

mkdir -p "$dest"
if [[ "$RUNNER_OS" != macOS ]] && { [[ "$source_dir" == . ]] || grep -q '^cpu-variants =' "$source_dir/packages/core/Cargo.toml"; }; then
  build_perf --features speechify-core/cpu-variants
  runtime="$source_dir/.build/speech/cpu"
  for variant in x64 haswell; do
    if [[ ! -f "$runtime/libggml-cpu-$variant.so" && ! -f "$runtime/ggml-cpu-$variant.dll" ]]; then
      echo "Missing $variant CPU module in $runtime" >&2
      exit 1
    fi
  done
  cp "$runtime"/* "$dest/"
else
  build_perf
fi
cp "target/release/$exe" "$dest/"
