#!/usr/bin/env bash
# Checks connect/tooling/known-bugs.sh judges nextest's per-test lines right, colored
# or not. Nightly run 42970305081 read colored FAIL lines as "no test ran".
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
e=$'\x1b'

fail_line="${e}[31;1m        FAIL${e}[0m [   0.703s] ( 1/27) ${e}[35;1mconnect_service::bin/connect_api${e}[0m ${e}[36mfuzz_test${e}[0m${e}[36m::${e}[0m${e}[34;1ma_bug${e}[0m"
pass_line="${e}[32;1m        PASS${e}[0m [   0.501s] ( 2/27) ${e}[35;1mconnect_service::bin/connect_api${e}[0m ${e}[36mfuzz_test${e}[0m${e}[36m::${e}[0m${e}[34;1ma_fixed_bug${e}[0m"
plain_fail="        FAIL [   0.703s] ( 1/27) connect_service::bin/connect_api fuzz_test::a_bug"

check() { # name, want exit, want text, report lines...
  local name=$1 want=$2 text=$3; shift 3
  printf '%s\n' "$@" >"$dir/report"
  local out code=0
  out=$(KNOWN_BUGS_REPORT="$dir/report" "$here/known-bugs.sh" 2>&1) || code=$?
  if [[ $code -ne $want || $out != *"$text"* ]]; then
    echo "FAIL $name: exit $code, output: $out" >&2
    exit 1
  fi
  echo "ok $name"
}

check "colored failures still fail" 0 "All 1 known-bug tests still fail" "$fail_line"
check "plain failures still fail" 0 "All 1 known-bug tests still fail" "$plain_fail"
check "a colored pass is a fixed bug" 1 "fuzz_test::a_fixed_bug" "$fail_line" "$pass_line"
check "nothing ran" 1 "No known-bug test ran" "Starting 0 tests"

# Only `connect bug:` ignores are known bugs; nightly 43376580141 counted
# site::test::dump_pages (ignored because it writes files) as a fixed bug.
repo="$dir/repo"
mkdir -p "$repo/crates/connect_fixture/src" "$repo/crates/other/src"
cat >"$repo/crates/connect_fixture/src/lib.rs" <<'RS'
//! A case marked `#[ignore = "connect bug: ..."]` is a known bug.
#[test]
#[ignore = "connect bug: drops the refresh token"]
fn a_bug() {}

#[test]
#[ignore = "writes files; run by hand"]
fn dump_pages() {}

#[tokio::test]
#[ignore = "connect bug: retries a 400"]
async fn another_bug() {}
RS
# Outside Connect's crates: in the monorepo, not Connect's bug to track.
cat >"$repo/crates/other/src/lib.rs" <<'RS'
#[test]
#[ignore = "connect bug: someone else's crate"]
fn not_connects() {}
RS
git -C "$repo" init -q && git -C "$repo" add -A
listed=$(cd "$repo" && KNOWN_BUGS_LIST=1 "$here/known-bugs.sh" | paste -sd' ' -)
case " $listed " in
  *" not_connects "*) echo "FAIL only Connect's crates are read: got '$listed'" >&2; exit 1 ;;
esac
echo "ok only Connect's crates are read"
if [[ $listed != "a_bug another_bug" ]]; then
  echo "FAIL only connect bugs are listed: got '$listed'" >&2
  exit 1
fi
echo "ok only connect bugs are listed"
