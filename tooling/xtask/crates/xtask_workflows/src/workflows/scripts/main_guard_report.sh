set -euo pipefail
shopt -s inherit_errexit

# Opens the pull request each suite's guard proposed, tells the culprit's pull
# request, and writes the message for the alerts channel to $MESSAGE. Runs no
# code from the repository. The guard jobs ran the code under test, so it
# trusts nothing they wrote but their text, and checks the proposal against
# `main`'s own history and the run's inputs: the culprit is a first-parent
# commit of `main` between the last green and the red commit that touches no
# protected path; the proposed commit (`change.patch`) is one commit on a
# `main` commit at or after the red one; and its tree is exactly the
# culprit's revert rebuilt here, or a fix that changes only files the culprit
# changed, none of them a test, test setup or config, or a file with a test
# in it. That the failing tests pass with it is the propose job's word; the
# pull request's review decides. Then it pushes the branch with the guard's
# token without forcing, opens a pull request and labels it for CI. Branch
# protection and review still decide whether it merges.
#
# $GUARD holds the guard jobs' artifacts (see main_guard.ts): per suite,
# `main-guard-<suite>` from the job that proposed a change, else
# `main-guard-found-<suite>` from the job that looked for the culprit. Only a
# proposal whose propose job succeeded ($RESULTS) is published, and one that
# succeeded without its artifact fails the job. A branch that already holds
# the same change, with or without an open pull request (both suites named
# the same culprit, or a re-run), is not pushed again. A publication that
# fails fails the job, after the message is written, so re-running the job
# retries it.

: "${GUARD:?}" "${MESSAGE:?}" "${RUN_URL:?}" "${GITHUB_REPOSITORY:?}"
: "${MAIN_GUARD_RED:?}" "${MAIN_GUARD_GREEN:?}"
# RESULTS: the guard jobs' results, as `find-web=success propose-web=skipped`.
echo "🛡️ Main guard ([run]($RUN_URL))" >"$MESSAGE"
# Only main's copy of the workflow publishes. Compared here because an
# expression's `==` ignores case: a branch named `Main` is not `main`.
if [ "${GITHUB_REF:-}" != refs/heads/main ]; then
  echo "This run is of ${GITHUB_REF:-no ref}, not main, so it publishes nothing." >>"$MESSAGE"
  GH_TOKEN=""
fi

# What main_guard.ts's PROTECTED matches.
protected_paths='(^|/)[^/]*([Mm][Ii][Gg][Rr][Aa][Tt]|[Bb][Aa][Cc][Kk][Ff][Ii][Ll][Ll])[^/]*(/|$)|^infra/|^\.github/workflows/|^\.github/services-config\.json$|(^|/)wrangler(\.[A-Za-z0-9_-]+)?\.(toml|jsonc?)$'
# What main_guard.ts's TEST_FILE matches: a fix may change none.
# Matched ignoring case.
test_paths='(^|/)([^/]*[._-])?(tests?|testing|specs?|fixtures?|setup|mocks?)([._-][^/]*)?$|(^|/)(tests?|testing|test[_-]?(utils?|helpers?|support)|testutils?|__tests__|fixtures?|snapshots?|__snapshots__|__mocks__)/|(^|/)(vitest|playwright|jest)\.[A-Za-z0-9_.]*config\.[cm]?[jt]s$|(^|/)\.config/nextest\.toml$'
# What main_guard.ts's TEST_CODE matches: a fix may change no file with a test in it.
test_code='#\[([A-Za-z0-9_]+::)?test\b|#\[cfg\(test\)\]|(^|[^.A-Za-z0-9_])(describe|it|test|bench)(\.[A-Za-z0-9_]+)?[[:space:]]*\('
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
  grep -qxF -e "$1" <<<"$first_parents"
}

# Whether $1 comes after $2 on main's first-parent history ($3 = or-equal
# allows the same commit).
after() {
  local position=0 line found_first="" found_second=""
  while IFS= read -r line; do
    position=$((position + 1))
    [ "$line" = "$1" ] && found_first=$position
    [ "$line" = "$2" ] && found_second=$position
  done <<<"$first_parents"
  # Newest first: a later commit has the smaller position.
  [ -n "$found_first" ] && [ -n "$found_second" ] || return 1
  if [ "${3:-}" = or-equal ]; then
    [ "$found_first" -le "$found_second" ]
  else
    [ "$found_first" -lt "$found_second" ]
  fi
}

# The files commit $1 changes against its first parent, one per line. Fails
# when git does, or when a name holds a newline, another control character,
# a quote or a backslash, which git prints quoted: no line could stand for it.
changed() {
  local names
  names=$(git -c core.quotePath=false diff --name-only --no-renames "$1^1" "$1")
  if grep -q '^"' <<<"$names"; then
    echo "${1:0:10} changes a path with an unusual character in its name" >&2
    return 1
  fi
  printf '%s\n' "$names"
}

# Whether commit $1 is one of the commits this run was asked about: after
# the last green commit and up to the red one.
in_range() {
  after "$1" "$MAIN_GUARD_GREEN" && after "$MAIN_GUARD_RED" "$1" or-equal
}

# Fails, saying why ($1), when grep with the other arguments selects a line
# of standard input, or cannot tell.
refuse_if() {
  local why=$1 status=0
  shift
  grep "$@" >&2 || status=$?
  case "$status" in
    1) return 0 ;;
    0) echo "$why" >&2 ;;
    *) echo "could not check: $why" >&2 ;;
  esac
  return 1
}

# Builds the guard's commit in $1 on branch $2, checks it against the
# culprit $4, and prints its tree.
build_candidate() {
  local dir=$1 branch=$2 onto=$3 culprit=$4 expected files culprit_files file rev blob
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
  [ -n "$files" ] || {
    echo "the commit changes nothing" >&2
    return 1
  }
  refuse_if "the commit touches a path no revert can undo" -E -e "$protected_paths" <<<"$files" || return 1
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
      refuse_if "the fix changes a test" -iE -e "$test_paths" <<<"$files" || return 1
      culprit_files=$(changed "$culprit")
      refuse_if "the fix changes a file the culprit did not" -vxF -e "$culprit_files" <<<"$files" || return 1
      while IFS= read -r file; do
        for rev in "$onto" HEAD; do
          # A file the commit adds or deletes has no blob on one side.
          if git cat-file -e "$rev:$file" 2>/dev/null; then
            blob=$(git cat-file blob "$rev:$file")
            refuse_if "the fix changes $file, which has tests in it" -qE -e "$test_code" <<<"$blob" || return 1
          fi
        done
      done <<<"$files"
      ;;
  esac
  git rev-parse 'HEAD^{tree}'
}

# Pushes the guard's commit in $1 and prints the pull request's URL.
open_pull_request() {
  local dir=$1 branch kind short outcome onto culprit culprit_files title body tree pr url head remote status number
  branch=$(cat "$dir/branch")
  outcome=$(cat "$dir/outcome")
  onto=$(cat "$dir/onto")
  culprit=$(cat "$dir/culprit")
  title=$(cat "$dir/title")
  [ -f "$dir/body.md" ] && [ ! -L "$dir/body.md" ] || {
    echo "the proposal's body is not a file" >&2
    return 1
  }
  body=$(cat "$dir/body.md")
  [ -n "$title" ] && [ -n "$body" ] || {
    echo "the proposal has no title or body" >&2
    return 1
  }
  [[ "$branch" =~ ^main-guard/(fix|revert)-([0-9a-f]{10})$ ]] || {
    echo "not a guard branch: $branch" >&2
    return 1
  }
  kind=${BASH_REMATCH[1]}
  short=${BASH_REMATCH[2]}
  [[ "$outcome" == "$kind" && "$onto" =~ ^[0-9a-f]{40}$ && "$culprit" =~ ^[0-9a-f]{40}$ && "$culprit" == "$short"* ]] || {
    echo "not the culprit's $outcome branch: $branch" >&2
    return 1
  }
  # The culprit is one of the commits this run was asked about.
  in_range "$culprit" || {
    echo "$culprit is not a commit of main after ${MAIN_GUARD_GREEN:0:10} and up to ${MAIN_GUARD_RED:0:10}" >&2
    return 1
  }
  after "$onto" "$MAIN_GUARD_RED" or-equal || {
    echo "$onto is not a commit of main at or after ${MAIN_GUARD_RED:0:10}" >&2
    return 1
  }
  culprit_files=$(changed "$culprit")
  refuse_if "the culprit touches a path no revert can undo" -E -e "$protected_paths" <<<"$culprit_files" || return 1
  tree=$(build_candidate "$dir" "$branch" "$onto" "$culprit")

  # A pull request from this repository's branch into main, if one is open.
  pr=$(gh pr list --head "$branch" --base main --state open --json url,isCrossRepository,headRefOid \
    --jq '[.[] | select(.isCrossRepository | not)][0] // empty | "\(.url) \(.headRefOid)"')
  status=0
  remote=$(git ls-remote --exit-code origin "refs/heads/$branch") || status=$?
  case "$status" in
    0)
      # An earlier attempt pushed it: exactly the same change, or refuse.
      head=${remote%%[[:space:]]*}
      git fetch --quiet origin "refs/heads/$branch"
      [ "$(git rev-parse FETCH_HEAD)" = "$head" ] &&
        [ "$(git rev-list --parents -n 1 "$head")" = "$head $onto" ] &&
        [ "$(git rev-parse "$head^{tree}")" = "$tree" ] || {
        echo "$branch already holds another change" >&2
        return 1
      }
      ;;
    2)
      [ -z "$pr" ] || {
        echo "a pull request for $branch is open without its branch" >&2
        return 1
      }
      # Fails, rather than replacing it, when the branch appeared meanwhile
      # at another commit (one created at `onto` fast-forwards: restrict who
      # can create `main-guard/*` branches).
      git -c core.hooksPath=/dev/null push --quiet origin "HEAD:refs/heads/$branch"
      head=$(git rev-parse HEAD)
      ;;
    *)
      echo "could not read $branch from the remote" >&2
      return 1
      ;;
  esac
  if [ -n "$pr" ]; then
    url=${pr% *}
  else
    url=$(printf '%s\n' "$body" | gh pr create --base main --head "$branch" --title "$title" --body-file -)
  fi
  number=${url##*/}
  [[ "$number" =~ ^[0-9]+$ ]] || {
    echo "not a pull request: $url" >&2
    return 1
  }
  # Label only the commit checked here: `run-ci` runs PR CI on it, as on any
  # pull request. A label left from an earlier attempt starts nothing, so a
  # re-run takes it off and adds it again.
  [ "$(gh pr view "$url" --json headRefOid --jq .headRefOid)" = "$head" ] || {
    echo "the pull request for $branch is at another commit" >&2
    return 1
  }
  labels=$(gh api --paginate "repos/$GITHUB_REPOSITORY/issues/$number/labels" --jq '.[].name')
  if grep -qxF run-ci <<<"$labels"; then
    # PR CI takes the label off as it starts, so it may be gone already.
    if ! gh api -X DELETE "repos/$GITHUB_REPOSITORY/issues/$number/labels/run-ci" >/dev/null; then
      labels=$(gh api --paginate "repos/$GITHUB_REPOSITORY/issues/$number/labels" --jq '.[].name')
      if grep -qxF run-ci <<<"$labels"; then
        echo "could not take the old run-ci label off $url" >&2
        return 1
      fi
    fi
  fi
  gh api "repos/$GITHUB_REPOSITORY/issues/$number/labels" -f 'labels[]=run-ci' >/dev/null
  echo "$url"
}

# Comments $2 on the pull request GitHub associates with the culprit's
# commit on main, unless a comment there already carries the culprit's
# marker.
tell_culprit() {
  local dir=$1 text=$2 pr culprit comments
  [ -f "$dir/culprit" ] || return 0
  culprit=$(cat "$dir/culprit")
  [[ "$culprit" =~ ^[0-9a-f]{40}$ ]] && in_range "$culprit" || {
    echo "Not telling an author: ${culprit:0:10} is not a commit of main after ${MAIN_GUARD_GREEN:0:10} and up to ${MAIN_GUARD_RED:0:10}." >>"$MESSAGE"
    return 0
  }
  pr=$(gh api "repos/$GITHUB_REPOSITORY/commits/$culprit/pulls" \
    --jq '[.[] | select(.base.ref == "main" and .merged_at != null)][0].number // empty')
  if ! [[ "$pr" =~ ^[0-9]+$ ]]; then
    echo "No pull request merged ${culprit:0:10}, so no author was told on one." >>"$MESSAGE"
    return 0
  fi
  comments=$(gh api --paginate "repos/$GITHUB_REPOSITORY/issues/$pr/comments" --jq '.[].body')
  if grep -qF -e "$(marker "$culprit")" <<<"$comments"; then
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
  outcome=""
  if [ "$(result "propose-$suite")" = success ]; then
    # What propose writes for each outcome; anything less is unreadable.
    outcome=$(cat "$dir/outcome" 2>/dev/null || true)
    case "$outcome" in
      fix | revert) required="message.md culprit branch onto title body.md change.patch" ;;
      recovered | unresolved | conflict) required="message.md culprit" ;;
      *) outcome="" required="" ;;
    esac
    for file in $required; do
      [ -f "$dir/$file" ] || outcome=""
    done
    if [ -z "$outcome" ]; then
      failed=1
      echo "The $suite suite's proposal could not be read: re-run the report job." >>"$MESSAGE"
      continue
    fi
    case "$outcome" in
      fix | revert) ;;
      *) publish=false ;;
    esac
  elif [ "$(result "find-$suite")" = success ]; then
    # A proposal counts only when its job succeeded; else what find wrote,
    # when find succeeded.
    dir="$GUARD/main-guard-found-$suite"
    publish=false
    [ -f "$dir/message.md" ] || continue
    outcome=$(cat "$dir/outcome" 2>/dev/null || true)
  else
    continue
  fi
  found=1
  text=$(cat "$dir/message.md")
  printf '\n%s\n\n' "$text" >>"$MESSAGE"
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
if [ "$found" = 0 ] && [ "$failed" = 0 ]; then
  echo "No failed test a report names, so nothing to bisect: read the red run." >>"$MESSAGE"
fi
cat "$MESSAGE"
exit "$failed"
