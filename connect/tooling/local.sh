#!/usr/bin/env bash
# Connect on this machine: the service, the mock vendors and a Postgres 17
# (lib/db.sh), from the repository root, inside Macro's `nix develop`.
#
#   connect/tooling/local.sh up|check [app ...]
#   connect/tooling/local.sh integration|acceptance
#
#   up           start the mock-vendor stack and keep it running; with
#                CONNECT_LOCAL_CUSTOMERS (a CONNECT_CUSTOMERS JSON array) it
#                seeds those customers instead of creating one
#   check        every live app (or the apps named) through the mock stack
#   integration  no mocks: the runner's default checks. Connect and the
#                runner read live CIMD apps' public OAuth metadata from the
#                vendors; own-app <APP>_CLIENT_ID/_SECRET default to
#                placeholders, which go nowhere (the runner never follows a
#                redirect to a vendor). A person runs it, never CI.
#   acceptance   no mocks: the runner's acceptance checks with a dev public
#                URL; reaches real vendors' authorization pages and needs every
#                own-app <APP>_CLIENT_ID/_SECRET. A person runs it, never CI.
set -euo pipefail

usage() {
  echo "usage: connect/tooling/local.sh up|check [app ...]" >&2
  echo "       connect/tooling/local.sh integration|acceptance" >&2
  exit 2
}
[[ $# -ge 1 ]] || usage
mode=$1
shift
case "$mode" in
  up|check) ;;
  integration|acceptance) [[ $# -eq 0 ]] || usage ;;
  *) usage ;;
esac
if [[ ( "$mode" == integration || "$mode" == acceptance ) && ( -n "${CI:-}" || -n "${GITHUB_ACTIONS:-}" ) ]]; then
  echo "local.sh $mode talks to real vendors: it does not run in CI" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
cd "$root"
# shellcheck source=lib/db.sh
source "$here/lib/db.sh"

started_at=$SECONDS
work=$(mktemp -d)
manifest="$work/manifest.json"
mock_log="$work/mocks.log"
api_log="$work/api.log"
mock_pid=
api_pid=

cleanup() {
  result=$?
  trap - EXIT INT TERM
  if [[ -n "$api_pid" ]]; then kill "$api_pid" 2>/dev/null || true; wait "$api_pid" 2>/dev/null || true; fi
  if [[ -n "$mock_pid" ]]; then kill "$mock_pid" 2>/dev/null || true; wait "$mock_pid" 2>/dev/null || true; fi
  connect_db_stop
  if (( result != 0 )); then
    echo "local stack logs: $work" >&2
    for log in "$mock_log" "$api_log"; do
      if [[ -f "$log" ]]; then echo "$(basename "$log"):" >&2; tail -n 30 "$log" >&2; fi
    done
  else
    rm -rf "$work"
  fi
  exit "$result"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# Built before the database starts, so a long first build holds no container.
# Macro crates compile their query macros from the repository's .sqlx.
# --bins, not --bin: --bin would apply to every package named.
SQLX_OFFLINE=${SQLX_OFFLINE:-true} \
  cargo build -p connect_vendor_mock -p connect_service -p connect_integration --bins
bin="${CARGO_TARGET_DIR:-$root/target}/debug"

connect_db_start local
export ENVIRONMENT=${ENVIRONMENT:-local}
export CONNECT_LOCAL_WRAPPING_KEY=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
mock_args=()
check_args=()
for app in "$@"; do mock_args+=(--app "$app"); check_args+=(--app "$app"); done
if [[ "$mode" == integration ]]; then
  # Placeholders for the own-app credentials Connect requires at startup;
  # they only ever appear in an authorization URL nobody follows.
  for app_dir in "$root"/crates/connect_registry/apps/*/; do
    prefix=$(basename "$app_dir" | tr '[:lower:]' '[:upper:]')
    for name in "${prefix}_CLIENT_ID" "${prefix}_CLIENT_SECRET"; do
      [[ -n "${!name:-}" ]] || export "$name=local-placeholder"
    done
  done
elif [[ "$mode" == acceptance ]]; then
  echo "acceptance: no mock vendors; Connect refuses to start unless every live own-app" >&2
  echo "app's <APP>_CLIENT_ID and <APP>_CLIENT_SECRET are set" >&2
else
  export CONNECT_VENDOR_MOCKS="$manifest"
  "$bin/connect-vendor-mocks" --manifest "$manifest" "${mock_args[@]}" >"$mock_log" 2>&1 &
  mock_pid=$!
  for ((attempt=0; attempt<100; attempt++)); do
    [[ -s "$manifest" ]] && break
    kill -0 "$mock_pid" 2>/dev/null || { echo "mock vendors stopped before writing the manifest" >&2; exit 1; }
    sleep 0.1
  done
  [[ -s "$manifest" ]] || { echo "mock manifest did not appear" >&2; exit 1; }
fi
# A port picked here is only free when it is picked: anything can bind it
# before Connect does, the mock vendors' ephemeral ports included (they bind
# just before). So the port is picked after the mocks are up, and when Connect
# loses the race it starts again on another one. A CONNECT_PORT that was given
# is used as is. CONNECT_LOCAL_TRY_PORT is tried first (local.test.sh hands it
# a port it holds, to prove the retry).
pick_port=0
[[ -n "${CONNECT_PORT:-}" ]] || pick_port=1
start_api() {
  if (( pick_port )) && [[ -n "${CONNECT_LOCAL_TRY_PORT:-}" ]]; then
    CONNECT_PORT=$CONNECT_LOCAL_TRY_PORT
    CONNECT_LOCAL_TRY_PORT=
  elif (( pick_port )); then
    CONNECT_PORT=$(python3 -c 'import socket; s=socket.socket(); s.bind(("0.0.0.0", 0)); print(s.getsockname()[1]); s.close()')
  fi
  base_url="http://localhost:${CONNECT_PORT}/"
  # Where browsers are sent; acceptance names the dev URL vendors know.
  if [[ "$mode" == acceptance ]]; then
    export CONNECT_PUBLIC_URL=https://connect.dev.macro.com/
  else
    export CONNECT_PUBLIC_URL="$base_url"
  fi
  export PORT="$CONNECT_PORT"
  if [[ "$mode" == up && -n "${CONNECT_LOCAL_CUSTOMERS:-}" ]]; then
    export CONNECT_CUSTOMERS="$CONNECT_LOCAL_CUSTOMERS"
  fi
  "$bin/connect_api" >"$api_log" 2>&1 &
  api_pid=$!
  for ((attempt=0; attempt<100; attempt++)); do
    if curl --silent --fail --max-time 2 "${base_url}health" >/dev/null; then return 0; fi
    if ! kill -0 "$api_pid" 2>/dev/null; then
      wait "$api_pid" 2>/dev/null || true
      api_pid=
      if grep -q AddrInUse "$api_log"; then return 3; fi
      echo "Connect stopped before health passed" >&2
      exit 1
    fi
    sleep 0.2
  done
  return 0
}
for ((start=1; ; start++)); do
  started=0
  start_api || started=$?
  (( started == 0 )) && break
  if (( ! pick_port || start >= 5 )); then
    echo "Connect's port ${CONNECT_PORT} was already in use" >&2
    exit 1
  fi
  echo "port ${CONNECT_PORT} was taken before Connect bound it; trying another" >&2
done
curl --silent --fail --max-time 2 "${base_url}health" >/dev/null || { echo "Connect health did not pass" >&2; exit 1; }

# up for a local Macro stack (`cargo x connect-for-stack`): the stack's
# customer, key and origins come from CONNECT_LOCAL_CUSTOMERS and Connect
# seeds it at startup (CONNECT_CUSTOMERS).
if [[ "$mode" == up && -n "${CONNECT_LOCAL_CUSTOMERS:-}" ]]; then
  customer_key="from CONNECT_LOCAL_CUSTOMERS"
else
  customer_output=$("$bin/connect_api" create-customer local --redirect-origin http://localhost:3000 2>>"$api_log")
  if ! customer_key=$(printf '%s\n' "$customer_output" | grep -E -m 1 '^ck_[0-9a-f-]{36}_[A-Za-z0-9_-]{43}$'); then
    echo "create-customer did not return a key" >&2
    exit 1
  fi
  unset customer_output
fi

if [[ "$mode" == up ]]; then
  echo "Connect: $base_url"
  echo "Local-only customer key: $customer_key"
  echo "Mock manifest: $manifest"
  if [[ -n "${CONNECT_LOCAL_CUSTOMERS:-}" ]]; then
    echo "Connect apps from the local Macro stack; grant consent on the mock vendor page."
  else
    echo "Open a connect session for an app with this key and http://localhost:3000 as the redirect origin."
    echo "Follow its connect URL in a browser and grant consent on the mock vendor page."
  fi
  while kill -0 "$api_pid" 2>/dev/null && kill -0 "$mock_pid" 2>/dev/null; do sleep 1; done
  echo "a local stack process stopped" >&2
  exit 1
fi

if [[ "$mode" == integration || "$mode" == acceptance ]]; then
  runner_args=()
  if [[ "$mode" == acceptance ]]; then
    runner_args=(--public-url "$CONNECT_PUBLIC_URL" --acceptance --dcr-only)
  fi
  result=0
  CONNECT_IT_CUSTOMER_KEY="$customer_key" "$bin/connect_integration" --base-url "$base_url" \
    --redirect-origin http://localhost:3000 "${runner_args[@]}" || result=$?
  echo "Local stack $mode: $((SECONDS - started_at))s"
  exit "$result"
fi

result=0
CONNECT_IT_CUSTOMER_KEY="$customer_key" "$bin/connect_integration" --mock-stack \
  --manifest "$manifest" --base-url "$base_url" \
  --redirect-origin http://localhost:3000 "${check_args[@]}" || result=$?
echo "Local stack check: $((SECONDS - started_at))s"
exit "$result"
