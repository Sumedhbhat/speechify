#!/usr/bin/env bash
set -euo pipefail

repo="$1"
run="$2"
attempt="${3:-1}"
dry_run="${DRY_RUN:-0}"

jobs="$(gh api --paginate "repos/$repo/actions/runs/$run/attempts/$attempt/jobs?per_page=100" --jq '.jobs[]' | jq -s .)"
bad="$(jq -c '[.[] | select(.conclusion == "failure" or .conclusion == "cancelled" or .conclusion == "timed_out" or .conclusion == "startup_failure")]' <<<"$jobs")"

if [ "$(jq length <<<"$bad")" -eq 0 ]; then
  echo "Run $run attempt $attempt has no failed jobs. Nothing to retry."
  exit 0
fi

never_started() {
  local job="$1" id runner steps
  id="$(jq -r .id <<<"$job")"
  runner="$(jq -r '.runner_name // ""' <<<"$job")"
  steps="$(jq '.steps // [] | length' <<<"$job")"
  [ "$steps" -eq 0 ] || return 1
  [ -z "$runner" ] && return 0
  gh api "repos/$repo/check-runs/$id/annotations" --jq '.[].message' | grep -q "was not acquired by Runner"
}

retry=1
while IFS= read -r job; do
  name="$(jq -r .name <<<"$job")"
  conclusion="$(jq -r .conclusion <<<"$job")"
  if never_started "$job"; then
    echo "never got a runner: $name ($conclusion)"
  else
    echo "real failure: $name ($conclusion)"
    retry=0
  fi
done < <(jq -c '.[]' <<<"$bad")

if [ "$retry" -eq 0 ]; then
  echo "At least one job really failed. Not retrying run $run."
  exit 0
fi

if [ "$dry_run" = "1" ]; then
  echo "Dry run: would retry the failed jobs of run $run."
  exit 0
fi

echo "Every failed job never got a runner. Retrying the failed jobs of run $run once."
gh api -X POST "repos/$repo/actions/runs/$run/rerun-failed-jobs" --silent
