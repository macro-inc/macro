#!/usr/bin/env bash
# Run every known-bug test and require each one to fail. A known bug is an
# ignored test whose reason starts "connect bug:" (#[ignore = "connect bug:
# ..."]); one that passes means the bug is fixed and the test should run on
# every PR again, so that is a failure here. A test ignored for any other
# reason isn't a bug and isn't run (site::test::dump_pages writes files and is
# run by hand). See connect/docs/testing.md, "Known bugs". Only Connect's
# sources count (crates/connect_*, services/connect_service), and the run is
# Connect's packages (test.sh, on its own Postgres 17); arguments go to nextest.
#
# KNOWN_BUGS_REPORT=<file> skips the run and judges a saved nextest report
# instead; connect/tooling/known-bugs.test.sh uses it. KNOWN_BUGS_LIST=1 prints the
# known-bug test names and exits.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
# The repository the caller is in (known-bugs.test.sh runs it in a fixture).
cd "$(git rev-parse --show-toplevel)"

report=$(mktemp)
trap 'rm -f "$report"' EXIT

# The name of the fn under each `#[ignore = "connect bug: ...` attribute.
known_bugs() {
  git ls-files -z -- ':(glob)crates/connect_*/**/*.rs' ':(glob)services/connect_service/**/*.rs' \
    | xargs -0 --no-run-if-empty awk '
    /^[[:space:]]*#\[ignore[[:space:]]*=[[:space:]]*"connect bug:/ { want = 1; next }
    want && match($0, /fn[[:space:]]+[A-Za-z0-9_]+/) {
      name = substr($0, RSTART, RLENGTH); sub(/^fn[[:space:]]+/, "", name)
      print name; want = 0
    }' | sort -u
}

if [[ -n "${KNOWN_BUGS_LIST:-}" ]]; then
  known_bugs
  exit 0
fi

if [[ -n "${KNOWN_BUGS_REPORT:-}" ]]; then
  cp "$KNOWN_BUGS_REPORT" "$report"
else
  names=$(known_bugs)
  if [[ -z "$names" ]]; then
    # Nothing marked is no known bugs, not a run that failed.
    echo "No connect bug tests: no known bugs."
    exit 0
  fi
  # Each name as a whole last path segment: test(/(^|::)name$/), or-ed.
  filter=$(sed -E 's#.*#test(/(^|::)&$/)#' <<<"$names" | paste -sd'|' -)
  # Failing tests are the expected outcome, so nextest's exit status is ignored
  # and the per-test lines decide. Color is off so the lines can be read: CI
  # sets CARGO_TERM_COLOR=always, which nextest follows.
  "$here/test.sh" --run-ignored only -E "$filter" \
    --no-fail-fast --status-level all --final-status-level none --color never "$@" 2>&1 \
    | tee "$report" || true
fi

# Strip ANSI escapes anyway, in case color comes back some other way.
plain=$(sed -E $'s/\x1b\\[[0-9;]*m//g' "$report")

passed=$( (grep -E '^\s+PASS \[' <<<"$plain" || true) | sed -E 's/^.*\) //' | sort -u)
failed=$( (grep -E '^\s+FAIL \[' <<<"$plain" || true) | sed -E 's/^.*\) //' | sort -u | wc -l)

if [[ -n "$passed" ]]; then
  echo "These known-bug tests now pass: their bug is fixed. Remove the #[ignore] so they run on every PR:" >&2
  printf '  %s\n' "$passed" >&2
  exit 1
fi
if [[ "${failed:-0}" -eq 0 ]]; then
  echo "No known-bug test ran: the run itself failed." >&2
  exit 1
fi
echo "All ${failed} known-bug tests still fail: every known bug is still there."
