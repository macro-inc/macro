#!/usr/bin/env bash
# Writes the untracked .bazelrc.user for the JS side of the Bazel experiment:
# Bazel's output root, disk cache and repository cache, and Bun's package cache
# in one shared state directory (so a fresh worktree starts from the caches
# every other worktree filled), plus the Nix dev shell's PATH as action env for
# the wasm-pack actions (bazel/js/wasm.bzl).
#
# Stand-in for the Rust side's tooling/bazel-experiment/bazel launcher, which
# writes the same file with the same paths. When that lands, it needs one more
# line for the JS side: --repo_env=BUN_INSTALL_CACHE_DIR=<state>/bun-cache.
#
# usage: tooling/bazel-experiment/write-bazelrc-user.sh [state dir]
#   default state dir: $BAZEL_EXPERIMENT_STATE or ~/.local/state/bazel-experiment
#   BAZEL_EXPERIMENT_JOBS caps Bazel's parallelism (default 16; shared machine).
#   BAZEL_EXPERIMENT_WASM_MACHINE_CACHE=0 makes wasm actions always build
#   instead of reading `just run_local`'s machine cache of wasm packages.
set -euo pipefail

state="${1:-${BAZEL_EXPERIMENT_STATE:-$HOME/.local/state/bazel-experiment}}"
root="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
jobs="${BAZEL_EXPERIMENT_JOBS:-16}"
mkdir -p "$state/js-devenv"

# The dev shell's environment, cached per hash of the Nix inputs.
key="$(cat "$root/flake.lock" "$root/flake.nix" $(find "$root/nix" -name '*.nix' | sort) | sha256sum | cut -c1-20)"
env_json="$state/js-devenv/$key.json"
if [ ! -s "$env_json" ]; then
  echo "write-bazelrc-user: evaluating the Nix dev shell ($key)" >&2
  nix print-dev-env --json --profile "$state/js-devenv/profile-$key" "$root#default" > "$env_json.tmp"
  mv "$env_json.tmp" "$env_json"
fi
path="$(jq -r '.variables.PATH.value' "$env_json" | tr ':' '\n' | grep '^/nix/store/' | paste -sd:)"
# `nix develop` keeps the caller's PATH after the shell's, and web scripts and
# their tests spawn two tools the shell does not provide: git (tests that make
# their own repository) and hostname (scripts/dev-https.ts). js_run appends the
# host's (//bazel/js:extra_path), resolved to their store paths so every
# worktree writes the same value.
extra=""
for tool in git hostname; do
  dir="$(dirname "$(readlink -f "$(command -v "$tool")")")"
  case ":$path:$extra:" in *":$dir:"*) ;; *) extra="${extra:+$extra:}$dir" ;; esac
done

{
  echo "# Written by tooling/bazel-experiment/write-bazelrc-user.sh; not tracked."
  echo "startup --output_user_root=$state/root"
  echo "common --disk_cache=$state/disk-cache"
  echo "common --repository_cache=$state/repo-cache"
  echo "common --repo_env=BUN_INSTALL_CACHE_DIR=$state/bun-cache"
  # The dev shell's Node, which CI's web jobs run too (bazel/js/node.bzl).
  echo "common --repo_env=JS_NODE=$(readlink -f "$(PATH="$path" command -v node)")"
  # Only /nix/store entries: the same value in every worktree, so the shared
  # disk cache keys of the actions that use it don't split.
  echo "common --action_env=PATH=$path"
  echo "build --//bazel/js:extra_path=$extra"
  if [ "${BAZEL_EXPERIMENT_WASM_MACHINE_CACHE:-1}" != 0 ]; then
    # wasm actions copy an entry of the machine cache `just run_local` and CI's
    # script fill when one has the package's key (bazel/js/wasm_pack.mjs).
    echo "build --//bazel/js:wasm_machine_cache=$HOME/.cache/macro-local/wasm-pkgs"
  fi
  # Shared machine: cap Bazel's parallelism instead of using every core.
  echo "build --jobs=$jobs"
  echo "build --local_resources=cpu=$jobs"
  echo "build --local_resources=memory=HOST_RAM*.4"
} > "$root/.bazelrc.user"
echo "wrote $root/.bazelrc.user (state: $state)"
