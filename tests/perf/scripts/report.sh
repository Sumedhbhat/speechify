#!/usr/bin/env bash
set -euo pipefail

perf=.build/perf
columns=()
measured=0
missing=()
for os in Linux macOS Windows; do
  folder="$perf/perf-readings-$os"
  if [ -f "$folder/readings.jsonl" ]; then
    measured=1
    columns+=(--column "$os=$folder/readings.jsonl")
  elif [ ! -f "$folder/unchanged" ]; then
    missing+=("$os")
    columns+=(--column "$os=$folder/readings.jsonl")
  fi
done

commit="${HEAD_SHA:0:7}"
if [ -n "${PR:-}" ]; then
  title="Performance for \`$commit\` against \`$BASE_REF\`"
else
  title="Performance of \`$commit\`"
fi

status=0
if [ "$measured" = 1 ]; then
  cargo run --release --locked -q -p speechify-perf-report -- "${columns[@]}" \
    --base base --head head --title "$title" \
    --markdown "$perf/comment.md" --json "$perf/performance.json" || status=$?
  [ "$status" = 0 ] || [ "$status" = 3 ] || exit "$status"
  cat tests/perf/how-to-read.md >> "$perf/comment.md"
  printf '\nHow it works: [docs/performance.md](%s/%s/blob/%s/docs/performance.md)\n' \
    "$GITHUB_SERVER_URL" "$GITHUB_REPOSITORY" "$HEAD_SHA" >> "$perf/comment.md"
elif [ "${#missing[@]}" = 0 ]; then
  printf '## %s\n\nNo production code changed, so nothing was measured.\n' "$title" > "$perf/comment.md"
else
  printf '## %s\n\nNo measurements arrived.\n' "$title" > "$perf/comment.md"
fi
if [ "${#missing[@]}" != 0 ]; then
  printf '\nNot measured, because its Measure job failed or was cancelled: %s.\n' "${missing[*]}" >> "$perf/comment.md"
fi
printf '\n[Measurements](%s)\n' "$RUN_URL" >> "$perf/comment.md"
cat "$perf/comment.md" >> "$GITHUB_STEP_SUMMARY"

if [ "$status" = 3 ]; then
  echo "verdict=A measurement is slower than on the base branch, or had too few rounds to judge." >> "$GITHUB_OUTPUT"
elif [ "${#missing[@]}" != 0 ]; then
  echo "verdict=No measurements arrived from ${missing[*]}." >> "$GITHUB_OUTPUT"
fi
