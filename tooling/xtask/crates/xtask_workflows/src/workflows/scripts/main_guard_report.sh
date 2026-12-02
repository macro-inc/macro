set -euo pipefail
shopt -s inherit_errexit

# Opens the pull request each suite's guard proposed, tells the culprit's pull
# request, and writes the message for the alerts channel to $MESSAGE. Runs no
# code from the repository and trusts nothing the guard jobs wrote but their
# text: from `main`'s own history it checks that the culprit is a commit of
# `main` that touches no protected path, applies the proposed commit
# (`change.patch`) to the `main` commit it was made on, and checks that the
# result is that commit plus exactly the culprit's revert, or a fix that
# changes only files the culprit changed and no test. Then it pushes the
# branch with the guard's token without forcing and opens a pull request
# labelled for CI. Branch protection and review still decide whether it
# merges.
#
# $GUARD holds the guard jobs' artifacts (see main_guard.ts): per suite,
# `main-guard-<suite>` from the job that proposed a change, else
# `main-guard-found-<suite>` from the job that looked for the culprit. Only a
# proposal whose job succeeded in this attempt ($RESULTS) is published. A
# branch that already holds the same change, with or without an open pull
# request (both suites named the same culprit, or a re-run), is not pushed
# again. A publication that fails fails the job, after the message is
# written, so re-running the job retries it.

: "${GUARD:?}" "${MESSAGE:?}" "${RUN_URL:?}" "${GITHUB_REPOSITORY:?}"
# RESULTS: the guard jobs' results, as `find-web=success propose-web=skipped`.
echo "🛡️ Main guard ([run]($RUN_URL))" >"$MESSAGE"
# Only main's copy of the workflow publishes. Compared here because an
# expression's `==` ignores case: a branch named `Main` is not `main`.
if [ "${GITHUB_REF:-}" != refs/heads/main ]; then
  echo "This run is of ${GITHUB_REF:-no ref}, not main, so it publishes nothing." >>"$MESSAGE"
  GH_TOKEN=""
fi

# What main_guard.ts's PROTECTED matches.
protected_paths='(^|/)[^/]*[Mm][Ii][Gg][Rr][Aa][Tt][^/]*(/|$)|^infra/|^\.github/workflows/|^\.github/services-config\.json$|(^|/)wrangler(\.[A-Za-z0-9_-]+)?\.(toml|jsonc?)$'
# What main_guard.ts's TEST_FILE matches: a fix may change none.
test_paths='(^|/)([^/]*[._-])?([Tt][Ee][Ss][Tt][Ss]?|[Ss][Pp][Ee][Cc][Ss]?|[Ff][Ii][Xx][Tt][Uu][Rr][Ee][Ss]?|[Ss][Ee][Tt][Uu][Pp]|[Mm][Oo][Cc][Kk][Ss]?)([._-][^/]*)?$|(^|/)(tests?|__tests__|fixtures?|snapshots?|__snapshots__|__mocks__)/|(^|/)\.config/nextest\.toml$'
marker() { echo "<!-- main-guard $1 -->"; }
main=$(git rev-parse refs/remotes/origin/main)
first_parents=$(git rev-list --first-parent "$main")

result() {
  local entry
  for entry in ${RESULTS:-}; do
    if [ "${entry%%=*}" = "$1" ]; then
      echo "${entry#*=}"
      return
    fi
  done
}

# Whether $1 is a commit on main's first-parent history.
on_main() {
  grep -qxF "$1" <<<"$first_parents"
}

# The files commit $1 changes against its first parent, one per line; fails
# when git does.
changed() {
  local names
  names=$(git diff --name-only -z --no-renames "$1^1" "$1")
  tr '\0' '\n' <<<"$names"
}

# Builds the guard's commit in $1 on branch $2, checks it against the
# culprit $4, and prints its tree.
build_candidate() {
  local dir=$1 branch=$2 onto=$3 culprit=$4 expected files culprit_files
  on_main "$onto" || {
    echo "$onto is not a commit of main" >&2
    return 1
  }
  git checkout --quiet -B "$branch" "$onto"
  git -c core.hooksPath=/dev/null am --quiet "$dir/change.patch" || {
    git am --abort || true
    echo "the patch does not apply to $onto" >&2
    return 1
  }
  [ "$(git rev-parse HEAD^)" = "$onto" ] || {
    echo "the patch is not one commit on $onto" >&2
    return 1
  }
  files=$(changed HEAD)
  if grep -E "$protected_paths" <<<"$files" >&2; then
    echo "the commit touches a path no revert can undo" >&2
    return 1
  fi
  case "$branch" in
    main-guard/revert-*)
      # The culprit's revert onto `onto`, rebuilt here: base the culprit,
      # ours `onto`, theirs the culprit's first parent. A conflict fails.
      expected=$(git merge-tree --write-tree --merge-base="$culprit" "$onto" "$culprit^1")
      [ "$(git rev-parse 'HEAD^{tree}')" = "$expected" ] || {
        echo "the commit is not the culprit's revert" >&2
        return 1
      }
      ;;
    main-guard/fix-*)
      if grep -E "$test_paths" <<<"$files" >&2; then
        echo "the fix changes a test" >&2
        return 1
      fi
      culprit_files=$(changed "$culprit")
      if grep -vxF "$culprit_files" <<<"$files" >&2; then
        echo "the fix changes a file the culprit did not" >&2
        return 1
      fi
      ;;
  esac
  git rev-parse 'HEAD^{tree}'
}

# Pushes the guard's commit in $1 and prints the pull request's URL.
open_pull_request() {
  local dir=$1 branch short onto culprit culprit_files tree pr url head
  branch=$(cat "$dir/branch")
  onto=$(cat "$dir/onto")
  culprit=$(cat "$dir/culprit")
  [[ "$branch" =~ ^main-guard/(fix|revert)-([0-9a-f]{10})$ ]] || {
    echo "not a guard branch: $branch" >&2
    return 1
  }
  short=${BASH_REMATCH[2]}
  [[ "$onto" =~ ^[0-9a-f]{40}$ && "$culprit" =~ ^[0-9a-f]{40}$ && "$culprit" == "$short"* ]] || {
    echo "not the culprit's branch: $branch" >&2
    return 1
  }
  on_main "$culprit" || {
    echo "$culprit is not a commit of main" >&2
    return 1
  }
  culprit_files=$(changed "$culprit")
  if grep -E "$protected_paths" <<<"$culprit_files" >&2; then
    echo "the culprit touches a path no revert can undo" >&2
    return 1
  fi
  tree=$(build_candidate "$dir" "$branch" "$onto" "$culprit")

  # A pull request from this repository's branch into main, if one is open.
  pr=$(gh pr list --head "$branch" --base main --state open --json url,isCrossRepository,headRefOid \
    --jq '[.[] | select(.isCrossRepository | not)][0] // empty | "\(.url) \(.headRefOid)"')
  if git fetch --quiet origin "refs/heads/$branch" 2>/dev/null; then
    head=$(git rev-parse FETCH_HEAD)
    # An earlier attempt pushed it: the same change, or refuse.
    [ "$(git rev-parse "$head^{tree}")" = "$tree" ] && [ "$(git rev-parse "$head^")" = "$onto" ] || {
      echo "$branch already holds another change" >&2
      return 1
    }
  else
    [ -z "$pr" ] || {
      echo "a pull request for $branch is open without its branch" >&2
      return 1
    }
    # Fails, rather than replacing it, when the branch appeared meanwhile.
    git -c core.hooksPath=/dev/null push --quiet origin "HEAD:refs/heads/$branch"
    head=$(git rev-parse HEAD)
  fi
  if [ -n "$pr" ]; then
    url=${pr% *}
    [ "${pr#* }" = "$head" ] || {
      echo "the open pull request for $branch is at another commit" >&2
      return 1
    }
  else
    url=$(gh pr create --base main --head "$branch" --title "$(cat "$dir/title")" --body-file "$dir/body.md")
  fi
  # `run-ci` runs PR CI on it, as on any pull request; a re-run adds it if the last one could not.
  gh pr edit "$url" --add-label run-ci >&2
  echo "$url"
}

# Comments $2 on the culprit's pull request, once per culprit: the one
# named in $1/pr, else the one GitHub associates with the commit.
tell_culprit() {
  local dir=$1 text=$2 pr="" culprit
  [ -f "$dir/culprit" ] || return 0
  culprit=$(cat "$dir/culprit")
  [[ "$culprit" =~ ^[0-9a-f]{40}$ ]] || return 0
  [ -f "$dir/pr" ] && pr=$(cat "$dir/pr")
  if ! [[ "$pr" =~ ^[0-9]+$ ]]; then
    pr=$(gh api "repos/$GITHUB_REPOSITORY/commits/$culprit/pulls" \
      --jq '[.[] | select(.base.ref == "main")][0].number // empty')
  fi
  if ! [[ "$pr" =~ ^[0-9]+$ ]]; then
    echo "No pull request merged ${culprit:0:10}, so no author was told on one." >>"$MESSAGE"
    return 0
  fi
  if gh api --paginate "repos/$GITHUB_REPOSITORY/issues/$pr/comments" --jq '.[].body' | grep -qF "$(marker "$culprit")"; then
    return 0
  fi
  printf '%s\n\n%s\n' "$text" "$(marker "$culprit")" | gh pr comment "$pr" --body-file - >&2
}

if [ -n "${GH_TOKEN:-}" ]; then
  # Before any fetch, so git uses the guard's token too.
  gh auth setup-git
fi

found=0
failed=0
for suite in web cloud; do
  dir="$GUARD/main-guard-$suite"
  publish=true
  # A proposal counts only when its job succeeded in this attempt.
  if [ ! -d "$dir" ] || [ "$(result "propose-$suite")" != success ]; then
    dir="$GUARD/main-guard-found-$suite"
    publish=false
  fi
  [ -f "$dir/message.md" ] || continue
  found=1
  [ -f "$dir/branch" ] || publish=false
  text=$(cat "$dir/message.md")
  printf '\n%s\n\n' "$text" >>"$MESSAGE"
  outcome=$(cat "$dir/outcome" 2>/dev/null || true)
  if [ -z "${GH_TOKEN:-}" ]; then
    if [ "$publish" = true ] && [ "${GITHUB_REF:-}" = refs/heads/main ]; then
      echo "MAIN_GUARD_TOKEN is not set, so \`$(cat "$dir/branch")\` was not pushed." >>"$MESSAGE"
    fi
    continue
  fi
  # One suite's failure does not stop the other's.
  set +e
  (
    set -e
    if [ "$publish" = true ]; then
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
  # Leave no half-applied patch or branch checkout for the next suite.
  git am --abort >/dev/null 2>&1 || true
  git reset --quiet --hard
  git checkout --quiet --detach "$main"
  if [ "$status" != 0 ]; then
    failed=1
    echo "Could not open the $suite suite's pull request or tell its culprit: read the run." >>"$MESSAGE"
  fi
done

for entry in ${RESULTS:-}; do
  case "$entry" in
    *=failure | *=cancelled) echo "The ${entry%%=*} guard job did not finish (${entry#*=}): read the run." >>"$MESSAGE" ;;
  esac
done
if [ "$found" = 0 ]; then
  echo "No failed test a report names, so nothing to bisect: read the red run." >>"$MESSAGE"
fi
cat "$MESSAGE"
exit "$failed"
