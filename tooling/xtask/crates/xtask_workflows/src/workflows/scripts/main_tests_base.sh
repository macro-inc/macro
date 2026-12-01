set -euo pipefail

# Writes `sha`: the newest commit of `main` this workflow passed at that the
# tested commit descends from, so a push tests every change since `main` last
# passed: the pushes the path filter skipped or the queue replaced, and the
# failing ones, until a run passes again. Empty for the nightly sweep and a
# run by hand, and when no pass is found, which runs every suite.
if [ "$EVENT" != "push" ]; then
  echo "A $EVENT run tests everything"
  echo "sha=" >> "$GITHUB_OUTPUT"
  exit 0
fi

passed=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/$WORKFLOW_FILE/runs?branch=main&status=success&per_page=50" \
  --jq '.workflow_runs[].head_sha')
for sha in $passed; do
  # `ahead`: the tested commit descends from it. A commit off `main`'s history
  # (a force push) is `diverged` and skipped.
  status=$(gh api "repos/$GITHUB_REPOSITORY/compare/$sha...$GITHUB_SHA" --jq .status) || continue
  case "$status" in
    ahead | identical)
      echo "main last passed at $sha; testing the changes since"
      echo "sha=$sha" >> "$GITHUB_OUTPUT"
      exit 0
      ;;
  esac
done

echo "No pass on main to compare with; running every suite"
echo "sha=" >> "$GITHUB_OUTPUT"
