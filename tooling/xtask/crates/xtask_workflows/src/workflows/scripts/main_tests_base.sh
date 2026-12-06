set -euo pipefail

# Writes `last_green`: the newest commit of `main` this workflow passed at
# that the tested commit descends from, for any event; the alert and the main
# guard read the range from it. Writes `sha`: the same commit for a push, so a
# push tests every change since `main` last passed (the pushes the path filter
# skipped or the queue replaced, and the failing ones, until a run passes
# again), and empty for the nightly sweep and a run by hand, which run every
# suite. Both are empty when no pass is found, which runs every suite.
# `main_caches`: whether the suites use the caches only `main` writes, for a
# run of `main` itself. Compared here because an expression's `==` ignores
# case, and a branch named `Main` is not `main`.
if [ "$GITHUB_REF" = refs/heads/main ]; then
  echo "main_caches=true" >> "$GITHUB_OUTPUT"
else
  echo "main_caches=false" >> "$GITHUB_OUTPUT"
fi

last_green=""
# Without the history every suite runs and the alert names no range.
if ! passed=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/$WORKFLOW_FILE/runs?branch=main&status=success&per_page=50" \
  --jq '.workflow_runs[].head_sha'); then
  echo "::warning::Could not read this workflow's passing runs; running every suite"
  passed=""
fi
for sha in $passed; do
  # `ahead`: the tested commit descends from it. A commit off `main`'s history
  # (a force push) is `diverged` and skipped.
  status=$(gh api "repos/$GITHUB_REPOSITORY/compare/$sha...$GITHUB_SHA" --jq .status) || continue
  case "$status" in
    ahead | identical)
      last_green=$sha
      break
      ;;
  esac
done
echo "last_green=$last_green" >> "$GITHUB_OUTPUT"

if [ "$EVENT" != "push" ]; then
  echo "A $EVENT run tests everything"
  echo "sha=" >> "$GITHUB_OUTPUT"
elif [ -n "$last_green" ]; then
  echo "main last passed at $last_green; testing the changes since"
  echo "sha=$last_green" >> "$GITHUB_OUTPUT"
else
  echo "No pass on main to compare with; running every suite"
  echo "sha=" >> "$GITHUB_OUTPUT"
fi
