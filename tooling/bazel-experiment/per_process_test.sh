#!/usr/bin/env bash
# Runs each test of a built rust_test target in its own process, as CI's nextest
# does, from the target's runfiles with the environment Bazel gives tests. Shows
# whether a failure under `bazel test` (one libtest process per target) comes
# from tests sharing a process.
#
#   tooling/bazel-experiment/per_process_test.sh <package> <target> <jobs> <out-dir>
#   e.g. per_process_test.sh crates/agent_harness lib_test 16 /path/to/out
#
# Build the target first (`bazel build --//bazel/rust:profile=test ...`, plus
# the testdb flags for a `postgres` target). Uses this checkout's testdb.sh
# URLs when it is up; writes one log per test and results.txt (exit code, test
# name) to <out-dir>. Skips #[ignore] tests, as nextest does; exits 1 if any
# test fails or has no result.
set -uo pipefail

if [ $# -ne 4 ]; then
  echo "usage: $0 <package> <target> <jobs> <out-dir>" >&2
  exit 2
fi
pkg=$1 target=$2 jobs=$3 out=$4
case $jobs in
'' | *[!0-9]* | 0)
  echo "per_process_test: <jobs> must be a positive number, not '$jobs'" >&2
  exit 2
  ;;
esac
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
bin=$(readlink -f "$repo/bazel-bin/$pkg/$target")
runfiles=$(readlink -f "$repo/bazel-bin/$pkg/$target.runfiles/_main")
# This checkout's test database, if it is up; tests that need none run without.
if urls=$("$repo/tooling/bazel-experiment/testdb.sh" urls 2>/dev/null); then
  url=$(sed -n 1p <<<"$urls") redis=$(sed -n 2p <<<"$urls")
else
  url=postgres://testdb-is-not-running redis=redis://testdb-is-not-running
fi
# The test PATH bazelrc_user.py writes for `bazel test`.
path=$(sed -n 's/^test --test_env=PATH=//p' "$repo/.bazelrc.user" | tr -d "'")
mkdir -p "$out"
out=$(readlink -f "$out")
cd "$runfiles" || exit 1
list() {
  "$bin" --list --format terse "$@" >"$out/list.raw" || {
    echo "per_process_test: $bin --list failed" >&2
    exit 1
  }
  sed -n 's/: test$//p' "$out/list.raw" | sort
}
list >"$out/all.txt"
list --ignored >"$out/ignored.txt"
comm -23 "$out/all.txt" "$out/ignored.txt" >"$out/tests.txt"
if [ ! -s "$out/tests.txt" ]; then
  echo "per_process_test: no tests to run in $bin" >&2
  exit 1
fi
export bin out url redis path
run_one() {
  name=$1
  log="$out/$(printf '%s' "$name" | tr ':/' '__').log"
  env -i HOME="$out" PATH="$path" DATABASE_URL="$url" \
    REDIS_URI="$redis" REDIS_URL="$redis" \
    INSTA_UPDATE=no INSTA_WORKSPACE_ROOT=. \
    timeout 300 "$bin" --exact "$name" --test-threads 1 >"$log" 2>&1
  echo "$? $name"
}
export -f run_one
# One name per line, taken literally (no xargs quote processing).
xargs -d '\n' -n 1 -P "$jobs" -a "$out/tests.txt" bash -c 'run_one "$1"' _ >"$out/results.txt" || true
awk '{print $1}' "$out/results.txt" | sort | uniq -c
# Every test listed has a result, and every result is a pass.
if [ "$(wc -l <"$out/results.txt")" -ne "$(wc -l <"$out/tests.txt")" ]; then
  echo "per_process_test: $(wc -l <"$out/results.txt") results for $(wc -l <"$out/tests.txt") tests" >&2
  exit 1
fi
! grep -qv '^0 ' "$out/results.txt"
