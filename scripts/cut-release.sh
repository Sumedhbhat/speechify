#!/usr/bin/env bash
set -euo pipefail

line="${1:-}"
if [[ ! "$line" =~ ^[0-9]+\.[0-9]+$ ]]; then
  echo "Usage: scripts/cut-release.sh <major>.<minor>, such as 0.2" >&2
  exit 1
fi
branch="release/$line"
repo="$(gh repo view --json nameWithOwner --jq .nameWithOwner)"

if gh api "repos/$repo/branches/$branch" >/dev/null 2>&1; then
  echo "$branch exists already. Ship fixes to it with a pull request." >&2
  exit 1
fi

sha="$(gh api "repos/$repo/commits/main" --jq .sha)"
version="$(gh api -H "Accept: application/vnd.github.raw" "repos/$repo/contents/Cargo.toml?ref=$sha" |
  sed -n 's/^version = "\(.*\)"$/\1/p' | head -n 1)"
case "$version" in
  "$line".*) ;;
  *)
    echo "main is at version $version. Set it to $line.0 through a pull request first." >&2
    exit 1
    ;;
esac

id="$(gh api "repos/$repo/rulesets" --jq '.[] | select(.name == "release: retired") | .id')"
if [ -z "$id" ]; then
  echo "The \"release: retired\" ruleset is missing. Create it before cutting a release." >&2
  exit 1
fi
current="$(gh api "repos/$repo/rulesets/$id" --jq '.conditions.ref_name.exclude[0] // ""')"
current="${current#refs/heads/}"

if [ "$current" != "$branch" ]; then
  newest="$(printf '%s\n%s\n' "${current#release/}" "$line" | sort -V | tail -n 1)"
  if [ -n "$current" ] && [ "$newest" != "$line" ]; then
    echo "The current release line is $current; $branch would go backwards." >&2
    exit 1
  fi
  gh api -X PUT "repos/$repo/rulesets/$id" --input - >/dev/null <<EOF
{"conditions": {"ref_name": {"include": ["refs/heads/release/*"], "exclude": ["refs/heads/$branch"]}}}
EOF
  echo "Retired ${current:-nothing}; $branch is now the only release branch that takes changes."
fi

gh api -X POST "repos/$repo/git/refs" -f ref="refs/heads/$branch" -f sha="$sha" >/dev/null
echo "Created $branch at ${sha:0:7} ($version). The release workflow is publishing v$version."
echo "Next: set main's version to the following minor release through a pull request."
