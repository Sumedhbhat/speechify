#!/usr/bin/env bash
set -euo pipefail

comment=.build/perf/comment.md
marker="<!-- speechify-performance -->"
printf '%s\n' "$marker" >> "$comment"
existing="$(gh api "repos/$GH_REPO/issues/$PR/comments" --paginate \
  --jq "[.[] | select(.user.login == \"github-actions[bot]\" and (.body | contains(\"$marker\"))) | .id] | last // empty")"
if [ -n "$existing" ]; then
  gh api -X PATCH "repos/$GH_REPO/issues/comments/$existing" -F "body=@$comment" > /dev/null
else
  gh pr comment "$PR" --body-file "$comment"
fi
