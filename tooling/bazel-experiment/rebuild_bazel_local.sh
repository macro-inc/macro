#!/usr/bin/env bash
# Rebuild the Bazel-built service binaries and adopt them into a running
# instance: the Bazel flow's `just run_local rebuild`.
#
#   INSTANCE=bench-bazel tooling/bazel-experiment/rebuild_bazel_local.sh
#
# run_local adopts a prebuilt set with `just stack update --binaries-dir <dir>`, and
# only when <dir>'s path differs from the one mounted (the Nix-store contract:
# every build is a new path); the same path is "binaries unchanged". So builds
# alternate between two directories next to run_bazel_local.sh's. A changed
# set recreates every service container: run_local has no per-service reload
# for a prebuilt set, where its cargo rebuild restarts only the services whose
# binaries changed. When every assembled file is the inode already mounted
# (Bazel kept each output), nothing is adopted.
set -euo pipefail
here="$(\cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(\cd "$here/../.." && pwd)"
if [ -z "${IN_NIX_SHELL:-}" ]; then
  exec nix develop "$repo" --command "$0" "$@"
fi

state="${BAZEL_EXPERIMENT_STATE:-${XDG_STATE_HOME:-$HOME/.local/state}/bazel-experiment}"
instance="${INSTANCE:-bench-bazel}"
if [ "$instance" = "macro" ]; then
  echo "refusing the default instance; set INSTANCE to a named one" >&2
  exit 2
fi
bazel="${BAZEL:-$here/bazel}"
stack_json="$repo/infra/local/generated/$instance/stack.json"
recorded="$(python3 -I -c '
import json, sys
try:
    print(json.load(open(sys.argv[1])).get("binaries_dir") or "")
except OSError:
    pass' "$stack_json")"
if [ -z "$recorded" ]; then
  echo "instance $instance runs no prebuilt binaries dir; boot it with run_bazel_local.sh" >&2
  exit 2
fi

base="$state/binaries/$instance"
next="$base.a"
if [ "$(readlink -f "$recorded")" = "$(readlink -f "$next")" ]; then
  next="$base.b"
fi
\cd "$repo"
BAZEL="$bazel" "$here/assemble_local_stack.sh" "$next"

changed=0
for f in "$next"/*; do
  if [ "$(stat -c %i "$f")" != "$(stat -c %i "$recorded/$(basename "$f")" 2>/dev/null)" ]; then
    changed=1
    break
  fi
done
if [ "$changed" = 0 ]; then
  echo "Bazel rebuilt none of the stack's binaries; nothing to adopt"
  exit 0
fi
exec just stack update --instance "$instance" --binaries-dir "$next" "$@"
