#!/usr/bin/env bash
# Import Macro Connect from a macro-connect checkout into this repository.
#
#   connect/tooling/import-from-macro-connect.sh <macro-connect checkout> <commit> [mode ...]
#
# Each mode is a directory connect/tooling/import/<mode>/ with an executable
# `run`, called with: a clean export of the source at <commit>, the full commit
# id, and this repository's root. A mode rewrites exactly the paths it wrote
# last time; the commit it imported goes in connect/tooling/import/<mode>/UPSTREAM.
# With no mode, every mode present runs, in name order; a retired mode refuses,
# so name one. Commit the result as `chore(connect): sync <mode> to macro-connect <short id>`.
set -euo pipefail

if [ "$#" -lt 2 ]; then
  sed -n '2,11p' "$0" >&2
  exit 2
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(git -C "$here" rev-parse --show-toplevel)"
src="$1"
commit="$(git -C "$src" rev-parse --verify "$2^{commit}")"
shift 2

modes=("$@")
if [ "${#modes[@]}" -eq 0 ]; then
  for dir in "$here"/import/*/; do
    if [ -x "${dir}run" ]; then modes+=("$(basename "$dir")"); fi
  done
fi
if [ "${#modes[@]}" -eq 0 ]; then
  echo "no import modes under $here/import" >&2
  exit 2
fi

tree="$(mktemp -d)"
trap 'rm -rf "$tree"' EXIT
git -C "$src" archive --format=tar "$commit" | tar -x -C "$tree"

for mode in "${modes[@]}"; do
  run="$here/import/$mode/run"
  if [ ! -x "$run" ]; then
    echo "unknown import mode: $mode" >&2
    exit 2
  fi
  echo "── import $mode at ${commit:0:10}"
  "$run" "$tree" "$commit" "$root"
  printf '%s\n' "$commit" >"$here/import/$mode/UPSTREAM"
done
