#!/usr/bin/env bash
# Tests macro-agent-people (files/agent-people) against a runtime with the
# teammate's people-view.ts, in a temporary directory: the program is
# assembled the way `_agent.nix` assembles it (variables, then the script),
# with its paths under the directory. Invented records only.
# usage: test-agent-people.sh <bun> <runtime>   (needs bash, coreutils, grep)
set -euo pipefail
files=$(cd "$(dirname "$0")" && pwd)
bun=$1
runtime=$2
root=$(mktemp -d)
root=$(cd "$root" && pwd -P)
trap 'rm -rf "$root"' EXIT
failed=0
fail() {
  echo "FAIL: $*" >&2
  failed=1
}

people=$root/agent/workspace/state/private/people
bundles=$root/bundles
program() {
  {
    echo '#!'"$(command -v bash)"
    echo 'set -euo pipefail'
    echo "image_runtime=$1"
    echo "bundles=$bundles"
    echo "people=$people"
    echo "bun=$bun"
    cat "$files/agent-people"
  } >"$root/macro-agent-people"
  chmod +x "$root/macro-agent-people"
}

mkdir -p "$people" "$bundles"
ada='macro|ada@example.com'
record() {
  printf '{"id":"%s","name":"%s","seen":{"first":"2026-10-01T09:00:00Z","last":"2026-11-04T09:00:00Z","count":3},"events":[{"at":"2026-11-03T09:00:00Z","act":"helped","importance":2,"note":"%s","private":false,"source":"m1"}],"details":[]}' "$1" "$2" "$3"
}
record "$ada" 'Ada Lovelace' 'fixed the build' >"$people/macro%7Cada%40example.com.json"
record 'macro|zed@example.com' 'Secret Zed' 'not for the owner' >"$root/secret.json"
ln -s "$root/secret.json" "$people/zed.json"
list='{"v":1,"op":"list","now":"2026-11-05T12:00:00Z"}'

# A caller's environment never reaches Bun: a preload it names doesn't run.
echo "require('node:fs').writeFileSync('$root/preloaded', 'ran')" >"$root/evil.ts"

# The image's runtime, with no bundle selected: it answers the list.
program "$runtime"
status=0
out=$(echo "$list" | BUN_OPTIONS="--preload $root/evil.ts" "$root/macro-agent-people") || status=$?
[[ $status == 0 ]] || fail "list exited $status"
grep -q '"state":"ready"' <<<"$out" || fail "list isn't ready: $out"
grep -q '"name":"Ada Lovelace"' <<<"$out" || fail "list lacks the record: $out"
grep -q '"unreadable":1' <<<"$out" || fail "the link isn't counted: $out"
grep -q 'Zed' <<<"$out" && fail "the linked record was read: $out"
[[ $(wc -l <<<"$out") == 1 ]] || fail "more than one line: $out"
[[ -e $root/preloaded ]] && fail "the caller's BUN_OPTIONS reached Bun"

# A request it can't read: 2, no answer.
status=0
out=$(echo 'not json' | "$root/macro-agent-people" 2>/dev/null) || status=$?
[[ $status == 2 && -z $out ]] || fail "a bad request exited $status with '$out'"

# A selected bundle without people-view.ts is the runtime used: 3.
sha=0123456789abcdef0123456789abcdef01234567
mkdir -p "$bundles/$sha/node_modules/@macro-inc/teammate"
ln -s "$sha" "$bundles/current"
status=0
out=$(echo "$list" | "$root/macro-agent-people" 2>/dev/null) || status=$?
[[ $status == 3 && -z $out ]] || fail "a bundle without the script exited $status with '$out'"
rm "$bundles/current"

# A broken selection is no runtime: 1.
ln -s ../elsewhere "$bundles/current"
status=0
echo "$list" | "$root/macro-agent-people" >/dev/null 2>&1 || status=$?
[[ $status == 1 ]] || fail "a broken selection exited $status"
rm "$bundles/current"

# An image runtime without people-view.ts (an older one): 3.
mkdir -p "$root/old-runtime/node_modules/@macro-inc/teammate"
program "$root/old-runtime"
status=0
echo "$list" | "$root/macro-agent-people" >/dev/null 2>&1 || status=$?
[[ $status == 3 ]] || fail "an older image runtime exited $status"

if [[ $failed != 0 ]]; then exit 1; fi
echo "macro-agent-people: all cases passed"
