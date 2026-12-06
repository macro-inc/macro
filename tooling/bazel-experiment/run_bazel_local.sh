#!/usr/bin/env bash
# Boot `just run_local` on service binaries built by Bazel instead of cargo.
#
#   tooling/bazel-experiment/run_bazel_local.sh                  # instance bench-bazel
#   INSTANCE=agent-a tooling/bazel-experiment/run_bazel_local.sh --no-frontend
#   tooling/bazel-experiment/run_bazel_local.sh --assemble-only  # build + assemble, print the dir
#
# Steps:
#   1. bazel build the local-stack binaries target ($BAZEL_STACK_TARGET,
#      default //:local_stack_bins) with the experiment's launcher.
#   2. Assemble a flat directory holding one executable per run_local service,
#      named by its cargo bin (the --binaries-dir contract: run_local
#      bind-mounts it at /app/out, with /nix/store beside it).
#   3. just run_local --no-doppler --detach --binaries-dir <dir> --instance
#      $INSTANCE --traces off [extra args]. run_local then skips its cargo build;
#      xtask itself is still compiled by cargo, as with every `just` recipe.
#
# Assumptions about the Bazel side (owned by the bazel-rust worker):
#   - tooling/bazel-experiment/bazel is the launcher; it keeps every piece of
#     Bazel state under ~/.local/state/bazel-experiment.
#   - $BAZEL_STACK_TARGET builds every non-opt-in RustService of
#     tooling/xtask/crates/xtask_local/src/local/inventory.rs, with that
#     service's local_features, as executables whose basename is the cargo bin
#     name (stack.py lists them).
#   - If tooling/bazel-experiment/assemble_local_stack.sh exists (the bazel-rust
#     branch has one) it does steps 1 and 2 as `assemble_local_stack.sh <dir>`:
#     it builds //:local_stack_bins, hard-links each output by its cargo bin
#     name and checks each loads through a /nix/store dynamic linker.
#   - The binaries are linked like the dev shell's cargo output (Nix glibc and
#     its dynamic linker, /nix/store rpaths), since the containers see only
#     /app/out and /nix/store and run_local passes the dev shell's /nix/store
#     LD_LIBRARY_PATH entries.
#
# Teardown: just destroy_local --instance "$INSTANCE" (or `just run_local stop`
# to keep its volumes).
set -euo pipefail
here="$(\cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(\cd "$here/../.." && pwd)"
if [ -z "${IN_NIX_SHELL:-}" ]; then
  exec nix develop "$repo" --command "$0" "$@"
fi

state="${BAZEL_EXPERIMENT_STATE:-${XDG_STATE_HOME:-$HOME/.local/state}/bazel-experiment}"
target="${BAZEL_STACK_TARGET:-//:local_stack_bins}"
instance="${INSTANCE:-bench-bazel}"
if [ "$instance" = "macro" ]; then
  echo "refusing the default instance; set INSTANCE to a named one" >&2
  exit 2
fi
bin_dir="${BAZEL_BINARIES_DIR:-$state/binaries/$instance}"
bazel="${BAZEL:-$here/bazel}"
if [ ! -x "$bazel" ]; then
  echo "no Bazel launcher at $bazel (set BAZEL)" >&2
  exit 2
fi

assemble_only=0
if [ "${1:-}" = "--assemble-only" ]; then
  assemble_only=1
  shift
fi

\cd "$repo"
mkdir -p "$bin_dir"
if [ -x "$here/assemble_local_stack.sh" ]; then
  if [ "$target" != //:local_stack_bins ]; then
    echo "assemble_local_stack.sh builds //:local_stack_bins only; unset BAZEL_STACK_TARGET" >&2
    exit 2
  fi
  BAZEL="$bazel" "$here/assemble_local_stack.sh" "$bin_dir"
else
  "$bazel" build "$target"
  mapfile -t wanted < <(python3 -I -c '
import sys; sys.path.insert(0, sys.argv[1])
from stack import stack_bins
print("\n".join(b for b, _ in stack_bins()))' "$here")
  mapfile -t outputs < <("$bazel" cquery --//bazel/rust:profile=local --output=files "$target" 2>/dev/null)
  for name in "${wanted[@]}"; do
    src=""
    for out in "${outputs[@]}"; do
      if [ "$(basename "$out")" = "$name" ]; then src="$repo/$out"; break; fi
    done
    if [ -z "$src" ]; then
      echo "$target has no output named $name" >&2
      exit 1
    fi
    # A hard link costs nothing and survives Bazel replacing its output; fall
    # back to a copy across filesystems.
    ln -f "$(readlink -f "$src")" "$bin_dir/$name" 2>/dev/null \
      || cp -f --reflink=auto "$(readlink -f "$src")" "$bin_dir/$name"
  done
fi

if [ "$assemble_only" = 1 ]; then
  echo "$bin_dir"
  exit 0
fi
exec just run_local --no-doppler --detach --binaries-dir "$bin_dir" --instance "$instance" --traces off "$@"
