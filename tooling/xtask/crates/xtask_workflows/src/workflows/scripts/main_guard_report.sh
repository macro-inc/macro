set -euo pipefail
shopt -s inherit_errexit

# Opens the pull request each suite's guard proposed, tells the culprit's pull
# request, and writes the message for the alerts channel to $MESSAGE. Runs no
# code from the repository and trusts nothing the guard jobs wrote: it checks
# the branch name and base, applies the guard's commit (`change.patch`) to the
# `main` commit it was made on, refuses one that is not a single commit or that
# touches a protected path, pushes it with the guard's token without forcing,
# and opens a pull request labelled for CI. Branch protection and review still
# decide whether it merges.
#
# $GUARD holds the guard jobs' artifacts (see main_guard.ts): per suite,
# `main-guard-<suite>` from the job that proposed a change, else
# `main-guard-found-<suite>` from the job that looked for the culprit. Only a
# job that finished uploads one. A branch that already has an open pull
# request (both suites named the same culprit, or a re-run) is not pushed
# again.

: "${GUARD:?}" "${MESSAGE:?}" "${RUN_URL:?}" "${GITHUB_REPOSITORY:?}"
# RESULTS: the guard jobs' results, as `find-web=success propose-web=skipped`.
echo "🛡️ Main guard ([run]($RUN_URL))" >"$MESSAGE"

# What main_guard.ts's PROTECTED matches.
protected_paths='(^|/)migrations/|^infra/|^\.github/workflows/|^\.github/services-config\.json$|(^|/)wrangler(\.[A-Za-z0-9_-]+)?\.(toml|jsonc?)$'
marker() { echo "<!-- main-guard $1 -->"; }

# Pushes the guard's commit in $1 and prints the pull request's URL.
open_pull_request() {
  local dir=$1 branch onto url
  branch=$(cat "$dir/branch")
  onto=$(cat "$dir/onto")
  [[ "$branch" =~ ^main-guard/(fix|revert)-[0-9a-f]{10}$ ]] || {
    echo "not a guard branch: $branch" >&2
    return 1
  }
  [[ "$onto" =~ ^[0-9a-f]{40}$ ]] || {
    echo "not a commit: $onto" >&2
    return 1
  }
  url=$(gh pr list --head "$branch" --state open --json url --jq '.[0].url // empty')
  if [ -z "$url" ]; then
    # `onto` is on main: the guard checked out main, and nothing else.
    case "$(gh api "repos/$GITHUB_REPOSITORY/compare/$onto...main" --jq .status)" in
      ahead | identical) ;;
      *)
        echo "$onto is not on main" >&2
        return 1
        ;;
    esac
    git fetch --quiet --depth=2 origin "$onto"
    git checkout --quiet -B "$branch" "$onto"
    git -c core.hooksPath=/dev/null am --quiet "$dir/change.patch"
    [ "$(git rev-parse HEAD^)" = "$onto" ] || {
      echo "the patch is not one commit on $onto" >&2
      return 1
    }
    if git diff --name-only -z --no-renames HEAD^ HEAD | tr '\0' '\n' | grep -E "$protected_paths" >&2; then
      echo "the commit touches a path no revert can undo" >&2
      return 1
    fi
    # Fails, rather than replacing it, when a branch from an earlier run is there.
    git -c core.hooksPath=/dev/null push --quiet origin "HEAD:refs/heads/$branch"
    url=$(gh pr create --base main --head "$branch" --title "$(cat "$dir/title")" --body-file "$dir/body.md")
  fi
  # `run-ci` runs PR CI on it, as on any pull request; a re-run adds it if the last one could not.
  gh pr edit "$url" --add-label run-ci >&2
  echo "$url"
}

# Comments $2 on the culprit's pull request named in $1/pr, once per culprit.
tell_culprit() {
  local dir=$1 text=$2 pr culprit
  [ -f "$dir/pr" ] && [ -f "$dir/culprit" ] || return 0
  pr=$(cat "$dir/pr")
  culprit=$(cat "$dir/culprit")
  [[ "$pr" =~ ^[0-9]+$ && "$culprit" =~ ^[0-9a-f]{40}$ ]] || return 0
  if gh api --paginate "repos/$GITHUB_REPOSITORY/issues/$pr/comments" --jq '.[].body' | grep -qF "$(marker "$culprit")"; then
    return 0
  fi
  printf '%s\n\n%s\n' "$text" "$(marker "$culprit")" | gh pr comment "$pr" --body-file - >&2
}

if [ -n "${GH_TOKEN:-}" ]; then
  # Before the first fetch, so git uses the guard's token too.
  gh auth setup-git
fi

found=0
for suite in web cloud; do
  dir="$GUARD/main-guard-$suite"
  [ -d "$dir" ] || dir="$GUARD/main-guard-found-$suite"
  [ -f "$dir/message.md" ] || continue
  found=1
  text=$(cat "$dir/message.md")
  printf '\n%s\n\n' "$text" >>"$MESSAGE"
  outcome=$(cat "$dir/outcome" 2>/dev/null || true)
  if [ -z "${GH_TOKEN:-}" ]; then
    if [ -f "$dir/branch" ]; then
      echo "MAIN_GUARD_TOKEN is not set, so \`$(cat "$dir/branch")\` was not pushed." >>"$MESSAGE"
    fi
    continue
  fi
  # One suite's failure does not stop the other's.
  set +e
  (
    set -e
    if [ -f "$dir/branch" ]; then
      url=$(open_pull_request "$dir")
      echo "Pull request: $url" >>"$MESSAGE"
      tell_culprit "$dir" "$text"$'\n\n'"Pull request: $url"
    else
      case "$outcome" in
        protected | conflict | unresolved) tell_culprit "$dir" "$text" ;;
      esac
    fi
  )
  status=$?
  set -e
  if [ "$status" != 0 ]; then
    echo "Could not open the $suite suite's pull request or tell its culprit: read the run." >>"$MESSAGE"
  fi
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
