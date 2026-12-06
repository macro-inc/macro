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
# the testdb flags for a `postgres` target). Uses testdb.sh's URLs; writes one
# log per test and results.txt (exit code, test name) to <out-dir>.
set -uo pipefail

if [ $# -ne 4 ]; then
  echo "usage: $0 <package> <target> <jobs> <out-dir>" >&2
  exit 2
fi
pkg=$1 target=$2 jobs=$3 out=$4
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
bin=$(readlink -f "$repo/bazel-bin/$pkg/$target")
runfiles=$(readlink -f "$repo/bazel-bin/$pkg/$target.runfiles/_main")
url="postgres://user:password@127.0.0.1:${TESTDB_PG_PORT:-55434}/macrodb"
redis="redis://127.0.0.1:${TESTDB_REDIS_PORT:-6379}"
# The test PATH bazelrc_user.py writes for `bazel test`.
path=$(sed -n 's/^test --test_env=PATH=//p' "$repo/.bazelrc.user" | tr -d "'")
mkdir -p "$out"
out=$(readlink -f "$out")
cd "$runfiles" || exit 1
"$bin" --list --format terse 2>/dev/null | sed -n 's/: test$//p' >"$out/tests.txt"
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
xargs -a "$out/tests.txt" -P "$jobs" -I{} bash -c 'run_one "$@"' _ {} >"$out/results.txt"
awk '{print $1}' "$out/results.txt" | sort | uniq -c
