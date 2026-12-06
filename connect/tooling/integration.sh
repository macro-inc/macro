#!/usr/bin/env bash
# The connect_integration runner's checks.
#
#   connect/tooling/integration.sh local             local Connect, vendors' public metadata (local.sh integration)
#   connect/tooling/integration.sh local-acceptance  local Connect, real vendors (local.sh acceptance)
#   connect/tooling/integration.sh dev               against connect.dev.macro.com
#
# Each reaches real vendors or the dev deployment: a person runs them, never
# CI. dev needs CONNECT_IT_CUSTOMER_KEY. The hermetic equivalent is
# `local.sh check` (the mock vendors).
set -euo pipefail
if [[ -n "${CONNECT_CARGO_TARGET_DIR:-}" ]]; then
  export CARGO_TARGET_DIR="$CONNECT_CARGO_TARGET_DIR"
fi
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)

if [[ -n "${CI:-}" || -n "${GITHUB_ACTIONS:-}" ]]; then
  echo "integration.sh talks to real vendors or the dev deployment: it does not run in CI" >&2
  exit 2
fi
if [[ $# -ne 1 ]]; then
  echo "usage: connect/tooling/integration.sh local|local-acceptance|dev" >&2
  exit 2
fi

case "$1" in
  local)
    exec "$here/local.sh" integration
    ;;
  local-acceptance)
    exec "$here/local.sh" acceptance
    ;;
  dev)
    if [[ -z "${CONNECT_IT_CUSTOMER_KEY:-}" ]]; then
      echo "CONNECT_IT_CUSTOMER_KEY is required" >&2
      exit 2
    fi
    cd "$root"
    SQLX_OFFLINE=${SQLX_OFFLINE:-true} cargo run --quiet -p connect_integration -- \
      --base-url https://connect.dev.macro.com \
      --redirect-origin http://localhost:3000 \
      --acceptance
    ;;
  *)
    echo "usage: connect/tooling/integration.sh local|local-acceptance|dev" >&2
    exit 2
    ;;
esac
