#!/usr/bin/env bash
# One-command local run of connector_service: Postgres 16 and LocalStack KMS
# in Docker (compose.yaml, one project per instance, free ports), the binary
# built and migrated, booted with the local env, and its URLs printed.
#
#   services/connector_service/local/run.sh [options]     # from anywhere
#
# Options:
#   --instance NAME     instance name (default: this checkout's directory);
#                       each has its own containers, ports and state
#   --secrets FILE      the secrets JSON (default: secrets.example.json): a
#                       plain file outside the repository, or SOPS-encrypted
#                       (any file with a top-level "sops" key), run through
#                       `sops exec-file --no-fifo` (nixpkgs#sops when sops
#                       isn't on PATH). SOPS_AGE_KEY_FILE as set, else
#                       ~/.config/connector-dev/age.key for a file there
#   --forward KEY       run behind dev's callback forward under KEY, one of
#                       its allowlist's keys: `localhost` (the browser on this
#                       machine), or a tailnet key, served over `tailscale
#                       serve` HTTPS at the key's base (--forward-base).
#                       Pretends to be dev's public host; see the README
#   --forward-base URL  the https origin dev's forward maps a tailnet KEY to
#                       (`https://<tailnet host>`, no port); default
#                       $CONNECTOR_FORWARD_BASE
#   --app-origin URL    Macro's web app origin (OVERRIDE_APP_SERVICE_URL), the
#                       only callback a flow may land on
#   --traces auto|on|off  OTLP export to the machine's collector on :4317
#                       (auto: when something listens there; default)
#   --detach            run the service in the background (log and pid in the
#                       instance's state directory)
#   --no-build          use the last build
#   --down              stop what this instance started (its service, its
#                       containers and volumes, its tailscale mapping) and
#                       forget its ports
#
# Ports and state live in ${XDG_STATE_HOME:-~/.local/state}/connector-local/<instance>.
# Only containers of this instance's compose project, and only the tailscale
# mapping this script recorded, are ever removed.

set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
repo=$(cd "$here/../../.." && pwd)
state_root="${XDG_STATE_HOME:-$HOME/.local/state}/connector-local"

instance=$(basename "$repo")
secrets="$repo/services/connector_service/secrets.example.json"
forward=""
forward_base=${CONNECTOR_FORWARD_BASE:-}
app_origin=""
traces=auto
detach=false
build=true
down=false

die() {
  echo "run.sh: $*" >&2
  exit 1
}

while [ $# -gt 0 ]; do
  case "$1" in
    --instance) instance=${2:?--instance needs a name}; shift 2 ;;
    --secrets) secrets=${2:?--secrets needs a file}; shift 2 ;;
    --forward) forward=${2:?--forward needs a key of the dev forward}; shift 2 ;;
    --forward-base) forward_base=${2:?--forward-base needs an https origin}; shift 2 ;;
    --app-origin) app_origin=${2:?--app-origin needs a URL}; shift 2 ;;
    --traces) traces=${2:?--traces needs auto, on or off}; shift 2 ;;
    --detach) detach=true; shift ;;
    --no-build) build=false; shift ;;
    --down) down=true; shift ;;
    -h|--help) sed -n '2,38p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) die "unknown option $1 (--help lists them)" ;;
  esac
done

instance=$(printf '%s' "$instance" | tr '[:upper:]' '[:lower:]' | tr -c 'a-z0-9\n' '-')
[ -n "$instance" ] || die "an empty instance name"
project="connector-local-$instance"
state="$state_root/$instance"
compose=(docker compose -f "$here/compose.yaml" -p "$project")

if [ -n "$forward" ] && [ "$forward" != localhost ]; then
  if ! printf '%s' "$forward" | grep -Eq '^[a-z0-9][a-z0-9-]{0,31}$'; then
    die "--forward is a key of the dev forward (lowercase letters, digits, -), got $forward"
  fi
  if ! printf '%s' "$forward_base" | grep -Eq '^https://[A-Za-z0-9.-]+$'; then
    die "--forward $forward needs --forward-base or CONNECTOR_FORWARD_BASE: the https origin the dev forward maps it to, without a port or path"
  fi
fi
case "$traces" in
  auto|on|off) ;;
  *) die "--traces is auto, on or off" ;;
esac

# A free TCP port on 127.0.0.1, never one already handed out in this run.
taken=()
free_port() {
  local port
  while :; do
    port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
    case " ${taken[*]-} " in *" $port "*) continue ;; esac
    taken+=("$port")
    echo "$port"
    return
  done
}

# The tailscale serve mapping this instance recorded, if any.
remove_tailscale_mapping() {
  [ -f "$state/tailscale-port" ] || return 0
  local port
  port=$(cat "$state/tailscale-port")
  if tailscale serve status 2>/dev/null | grep -Eq "^https://[^ /]+:$port( |\$)"; then
    tailscale serve --https="$port" off >/dev/null
    echo "removed tailscale serve on port $port"
  fi
  rm -f "$state/tailscale-port"
}

stop_service() {
  [ -f "$state/service.pid" ] || return 0
  local pid
  pid=$(cat "$state/service.pid")
  # Only the process this script started, still running the same binary.
  # (A rebuilt binary reads as `<path> (deleted)`.)
  local exe
  exe=$(readlink "/proc/$pid/exe" 2>/dev/null || true)
  if kill -0 "$pid" 2>/dev/null && [ "$(cat "$state/service.bin" 2>/dev/null)" = "${exe% (deleted)}" ]; then
    kill "$pid"
    # Shutdown waits up to 20 s for scheduled rounds.
    for _ in $(seq 1 250); do
      kill -0 "$pid" 2>/dev/null || break
      sleep 0.1
    done
    echo "stopped connector_service (pid $pid)"
  fi
  rm -f "$state/service.pid" "$state/service.bin"
}

if $down; then
  [ -d "$state" ] || [ -n "$(docker ps -aq --filter "label=com.docker.compose.project=$project")" ] \
    || die "nothing started for instance $instance"
  stop_service
  remove_tailscale_mapping
  if [ -f "$state/ports.env" ]; then
    set -a
    # shellcheck disable=SC1091
    . "$state/ports.env"
    set +a
  fi
  CONNECTOR_LOCAL_PROJECT=$project CONNECTOR_LOCAL_PG_PORT=${pg_port:-1} CONNECTOR_LOCAL_KMS_PORT=${kms_port:-1} \
    "${compose[@]}" down --volumes --remove-orphans
  rm -rf "$state"
  echo "instance $instance is down"
  exit 0
fi

# --- secrets -----------------------------------------------------------------

secrets=$(cd "$(dirname "$secrets")" && pwd)/$(basename "$secrets")
[ -f "$secrets" ] || die "no secrets file $secrets"
sops=()
if jq -e 'type == "object" and has("sops")' "$secrets" >/dev/null 2>&1; then
  # SOPS-encrypted: decrypted by `sops exec-file` only for the service to
  # read; this script never prints or copies the plaintext.
  if command -v sops >/dev/null; then
    sops=(sops)
  else
    sops=(nix shell nixpkgs#sops -c sops)
  fi
  connector_dev="$HOME/.config/connector-dev"
  if [ -z "${SOPS_AGE_KEY_FILE:-}" ] && [ "$(dirname "$secrets")" = "$connector_dev" ] \
    && [ -f "$connector_dev/age.key" ]; then
    export SOPS_AGE_KEY_FILE="$connector_dev/age.key"
  fi
elif [ "${secrets#"$repo"/}" != "$secrets" ] \
  && [ "$secrets" != "$repo/services/connector_service/secrets.example.json" ]; then
  die "keep real secrets outside the repository, or SOPS-encrypted: $secrets"
fi

# --- ports and containers ----------------------------------------------------

mkdir -p "$state"
if [ -f "$state/ports.env" ]; then
  # shellcheck disable=SC1091
  . "$state/ports.env"
else
  pg_port=$(free_port)
  kms_port=$(free_port)
  private_port=$(free_port)
  public_port=$(free_port)
  printf 'pg_port=%s\nkms_port=%s\nprivate_port=%s\npublic_port=%s\n' \
    "$pg_port" "$kms_port" "$private_port" "$public_port" >"$state/ports.env"
fi
export CONNECTOR_LOCAL_PROJECT=$project CONNECTOR_LOCAL_PG_PORT=$pg_port CONNECTOR_LOCAL_KMS_PORT=$kms_port

echo "starting $project (Postgres :$pg_port, LocalStack KMS :$kms_port)"
"${compose[@]}" up -d --wait --quiet-pull >/dev/null

# --- the callback forward ----------------------------------------------------

hosted_url="http://localhost:$public_port"
public_url="$hosted_url"
legacy_url="$hosted_url"
forward_port=""
case "$forward" in
  localhost)
    # Dev sends the browser to http://localhost:<port>: the public port itself.
    forward_port=$public_port
    ;;
  ?*)
    command -v tailscale >/dev/null || die "--forward $forward needs tailscale"
    if [ -f "$state/tailscale-port" ]; then
      forward_port=$(cat "$state/tailscale-port")
    else
      status=$(tailscale serve status 2>/dev/null || true)
      while :; do
        forward_port=$(free_port)
        printf '%s\n' "$status" | grep -q ":$forward_port " || break
      done
      tailscale serve --bg --https="$forward_port" "http://127.0.0.1:$public_port" >/dev/null
      echo "$forward_port" >"$state/tailscale-port"
    fi
    hosted_url="$forward_base:$forward_port"
    ;;
esac
# A tailnet mapping from an earlier tailnet --forward run isn't wanted now.
case "$forward" in
  ""|localhost) remove_tailscale_mapping ;;
esac
if [ -n "$forward" ]; then
  public_url=https://connect.dev.macro.com
  legacy_url=https://connect-dev.macro.com
fi

# --- build -------------------------------------------------------------------

cd "$repo"
if $build || [ ! -x "$(sed -n 1p "$state/last-build" 2>/dev/null)" ]; then
  echo "building connector_service and the connector CLI"
  nix develop -c cargo build -p connector_service -p connector_cli --bins \
    --message-format=json-render-diagnostics \
    | jq -r 'select(.reason == "compiler-artifact" and .executable != null
        and (.target.name == "connector_service" or .target.name == "connector"))
        | "\(.target.name) \(.executable)"' >"$state/built"
  service_bin=$(awk '$1 == "connector_service" { print $2 }' "$state/built" | tail -n 1)
  cli_bin=$(awk '$1 == "connector" { print $2 }' "$state/built" | tail -n 1)
  [ -x "$service_bin" ] || die "the build produced no connector_service binary"
  printf '%s\n%s\n' "$service_bin" "$cli_bin" >"$state/last-build"
fi
bin=$(sed -n 1p "$state/last-build")
cli=$(sed -n 2p "$state/last-build")

# --- the connector token's local key pair ------------------------------------

# Outside the repository, shared by every instance; made once.
token_dir="$state_root/token"
token_issuer=local
token_audience=connector-service-local
[ -x "$cli" ] || die "the build produced no connector CLI"
if [ ! -f "$token_dir/connector-token.key.pem" ]; then
  mkdir -p "$(dirname "$token_dir")"
  "$cli" keygen --out "$token_dir" >/dev/null
  echo "made the local connector token key pair in $token_dir"
fi

# --- environment -------------------------------------------------------------

# Only what this script sets: nothing from the caller's shell or a hosted config.
unset CONNECTOR_SECRET_IDS CONNECTOR_SESSION_PREFIX CONNECTOR_CALLBACK_FORWARD APP_SECRETS_JSON \
  OVERRIDE_APP_SERVICE_URL
export ENVIRONMENT=local RUST_LOG="${RUST_LOG:-info}"
export PORT=$private_port PUBLIC_PORT=$public_port
export CONNECTOR_DATABASE_URL="postgres://postgres:password@127.0.0.1:$pg_port/postgres"
export LOCAL_AWS_URL="http://127.0.0.1:$kms_port" CONNECTOR_KMS_KEY_ID=alias/connector-local
# The events' signing key: the local value the local Macro stack's cognition
# checks with too (xtask_local's EVENTS_SIGNING_SECRET). Not a secret.
export CONNECTOR_EVENTS_SIGNING_SECRET=fake-local-events-signing-secret-not-a-secret
export OVERRIDE_CONNECTOR_PUBLIC_URL=$public_url
export OVERRIDE_CONNECTOR_LEGACY_PUBLIC_URL=$legacy_url
export OVERRIDE_CONNECTOR_HOSTED_URL=$hosted_url
[ -n "$app_origin" ] && export OVERRIDE_APP_SERVICE_URL=$app_origin
[ -n "$forward" ] && export CONNECTOR_CALLBACK_FORWARD="$forward:$forward_port"
# The connector token: verified with the local key pair's public half. The
# issuer and audience are what Macro's local minter uses.
export CONNECTOR_TOKEN_ISSUER=$token_issuer CONNECTOR_TOKEN_AUDIENCE=$token_audience
CONNECTOR_TOKEN_PUBLIC_KEYS=$(cat "$token_dir/public-keys.json")
export CONNECTOR_TOKEN_PUBLIC_KEYS

otlp=""
if [ "$traces" = on ] || { [ "$traces" = auto ] && (exec 3<>/dev/tcp/127.0.0.1/4317) 2>/dev/null; }; then
  otlp=http://127.0.0.1:4317
  export OTEL_EXPORTER_OTLP_ENDPOINT=$otlp
else
  unset OTEL_EXPORTER_OTLP_ENDPOINT
fi

"$bin" migrate

cat <<EOF

connector_service ($instance)
  private API   http://127.0.0.1:$private_port   (health: /health; a token on every other route)
  public pages  http://127.0.0.1:$public_port   (hosted page, callback, CIMD)
  hosted pages  $hosted_url/connect/{session}
  public origin $public_url$( [ -n "$forward" ] && echo "   (dev's: callbacks come back through dev's forward)" )
EOF
[ -n "$forward" ] && echo "  forward       state fwd.$forward.$forward_port.…  ->  $hosted_url/v1/oauth/callback"
[ -n "$app_origin" ] && echo "  app origin    $app_origin"
[ -n "$otlp" ] && echo "  traces        $otlp (Grafana: http://localhost:3001, service.name connector_service)"
echo "  database      $CONNECTOR_DATABASE_URL"
if [ -f "$token_dir/connector-token.key.pem" ]; then
  echo "  a token (300 s; mint one per use):"
  echo "    TOKEN=\$(ENVIRONMENT=local CONNECTOR_TOKEN_ISSUER=$token_issuer CONNECTOR_TOKEN_AUDIENCE=$token_audience \\"
  echo "      $cli mint-token --key $token_dir/connector-token.key.pem --user 'macro|someone@example.com')"
  echo "    curl -H \"Authorization: Bearer \$TOKEN\" http://127.0.0.1:$private_port/providers"
fi
echo "  stop          $0 --instance $instance --down"
echo

# Our own earlier run, if still up, gives its ports back; anything else on
# them is refused rather than answering in our place.
stop_service
for port in "$private_port" "$public_port"; do
  if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
    die "127.0.0.1:$port is taken by another process; --down this instance and run again for new ports"
  fi
done

# The service, with the secrets file (or, SOPS-encrypted, the decrypted copy
# sops exec-file hands it and removes when it exits).
run_service() {
  if [ ${#sops[@]} -gt 0 ]; then
    # shellcheck disable=SC2016 # expanded by the shell sops starts
    CONNECTOR_BIN=$bin "${sops[@]}" exec-file --no-fifo --filename secrets.json "$secrets" \
      'CONNECTOR_LOCAL_SECRETS_FILE={} "$CONNECTOR_BIN"'
  else
    CONNECTOR_LOCAL_SECRETS_FILE=$secrets exec "$bin"
  fi
}

if $detach; then
  (run_service) >"$state/service.log" 2>&1 &
  pid=$!
  echo "$pid" >"$state/service.pid"
  # The binary's own pid: sops (and nix shell) run it as a descendant.
  descendant_running() {
    local p
    [ "$(readlink "/proc/$1/exe" 2>/dev/null)" = "$bin" ] && { echo "$1"; return 0; }
    for p in $(pgrep -P "$1" || true); do
      descendant_running "$p" && return 0
    done
    return 1
  }
  for _ in $(seq 1 300); do
    if found=$(descendant_running "$pid"); then pid=$found; break; fi
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.1
  done
  echo "$pid" >"$state/service.pid"
  echo "$bin" >"$state/service.bin"
  for _ in $(seq 1 600); do
    if curl -fs "http://127.0.0.1:$public_port/health" >/dev/null 2>&1; then
      echo "up (pid $pid); log: $state/service.log"
      exit 0
    fi
    kill -0 "$pid" 2>/dev/null || { tail -n 30 "$state/service.log" >&2; die "the service exited"; }
    sleep 0.2
  done
  die "the service didn't answer /health in 2 minutes; log: $state/service.log"
fi

run_service
