set -euo pipefail

# Opens the pull request each guard job proposed and writes the message for
# the alerts channel to $MESSAGE. Runs no code from the repository: it only
# applies the guard's commit (`change.patch`) to the `main` commit it was made
# on, pushes it with the guard's token, and opens a pull request labelled for
# CI. Branch protection and review still decide whether it merges.
#
# $GUARD holds one directory per guard job (see main_guard.ts). A branch that
# already has an open pull request (both suites named the same culprit, or a
# re-run) is not pushed again.

: "${GUARD:?}" "${MESSAGE:?}" "${RUN_URL:?}"
# RESULTS: the guard jobs' results, as `web=success cloud=skipped`.
echo "🛡️ Main guard ([run]($RUN_URL))" >"$MESSAGE"

shopt -s nullglob
found=0
for dir in "$GUARD"/*/; do
  found=1
  {
    echo
    cat "$dir/message.md"
    echo
  } >>"$MESSAGE"
  [ -f "$dir/branch" ] || continue
  branch=$(cat "$dir/branch")
  if [ -z "${GH_TOKEN:-}" ]; then
    echo "MAIN_GUARD_TOKEN is not set, so \`$branch\` was not pushed." >>"$MESSAGE"
    continue
  fi
  url=$(gh pr list --head "$branch" --state open --json url --jq '.[0].url // empty')
  if [ -z "$url" ]; then
    onto=$(cat "$dir/onto")
    git fetch --quiet --depth=1 origin "$onto"
    git checkout --quiet -B "$branch" "$onto"
    git am --quiet "$dir/change.patch"
    gh auth setup-git
    # A branch left by an earlier run, whose pull request was closed, is replaced.
    git -c core.hooksPath=/dev/null push --quiet --force origin "HEAD:refs/heads/$branch"
    # `run-ci` runs PR CI on it, as on any pull request.
    url=$(gh pr create --base main --head "$branch" --title "$(cat "$dir/title")" --body-file "$dir/body.md" --label run-ci)
  fi
  echo "Pull request: $url" >>"$MESSAGE"
done

for result in ${RESULTS:-}; do
  case "$result" in
    *=failure | *=cancelled) echo "The ${result%%=*} guard job did not finish (${result#*=}): read the run." >>"$MESSAGE" ;;
  esac
done
if [ "$found" = 0 ]; then
  echo "No failed test a report names, so nothing to bisect: read the red run." >>"$MESSAGE"
fi
cat "$MESSAGE"
