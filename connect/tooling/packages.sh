#!/usr/bin/env bash
# Connect's Cargo packages: every workspace member named connect_*, one per
# line, sorted. Computed, so crates added or removed later need no edit here.
set -euo pipefail
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
cargo metadata --no-deps --format-version 1 --locked \
  | jq -r '.packages[].name | select(startswith("connect_"))' | sort
