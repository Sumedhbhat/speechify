#!/usr/bin/env bash
set -euo pipefail

perf=.build/perf
marker="<!-- speechify-performance -->"
columns=()
measured=0
for os in Linux macOS Windows; do
  readings="$perf/perf-readings-$os/readings.jsonl"
  [ -f "$readings" ] && measured=1
  [ -f "$perf/perf-readings-$os/unchanged" ] || columns+=(--column "$os=$readings")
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
  printf 'How it works: [docs/performance.md](%s/%s/blob/%s/docs/performance.md)\n' \
    "$GITHUB_SERVER_URL" "$GH_REPO" "$HEAD_SHA" >> "$perf/comment.md"
else
  printf '## %s\n\nNo production code changed, so nothing was measured.\n' "$title" > "$perf/comment.md"
fi
printf '\n[Measurements](%s)\n%s\n' "$RUN_URL" "$marker" >> "$perf/comment.md"
cat "$perf/comment.md" >> "$GITHUB_STEP_SUMMARY"

if [ -n "${PR:-}" ]; then
  existing="$(gh api "repos/$GH_REPO/issues/$PR/comments" --paginate \
    --jq "[.[] | select(.body | contains(\"$marker\")) | .id] | last // empty")"
  if [ -n "$existing" ]; then
    gh api -X PATCH "repos/$GH_REPO/issues/comments/$existing" -F "body=@$perf/comment.md" > /dev/null
  else
    gh pr comment "$PR" --body-file "$perf/comment.md"
  fi
fi

if [ "$status" = 3 ]; then
  echo "::error::A measurement is worse than on the base branch. See the table above."
  exit 1
fi
