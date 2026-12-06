# shellcheck shell=bash
# Sourced by Connect's tooling: "give me a Postgres 17 for Connect".
#
#   connect_db_start <purpose>   exports DATABASE_URL
#   connect_db_stop              removes what connect_db_start started
#
# CONNECT_DATABASE_URL names a server to use as is (nothing is started).
# Otherwise the `db` service of connect/docker-compose.yml starts on a loopback
# port (CONNECT_LOCAL_DB_PORT, empty for an ephemeral one) under its own
# compose project, CONNECT_DB_PROJECT (alias CONNECT_LOCAL_PROJECT; default
# connect-<purpose>-<pid>, so runs on one machine never share one).
#
# DATABASE_URL itself is never read: Macro's dev shell pins it to MacroDB in
# every shell, so it can't mean "use this server" here.

connect_db_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
connect_db_compose=()
connect_db_override=

connect_db_start() {
  local purpose=${1:?connect_db_start needs a purpose}
  if [[ -n "${CONNECT_DATABASE_URL:-}" ]]; then
    export DATABASE_URL="$CONNECT_DATABASE_URL"
    return 0
  fi
  local project=${CONNECT_DB_PROJECT:-${CONNECT_LOCAL_PROJECT:-connect-$purpose-$$}}
  connect_db_override=$(mktemp)
  cat >"$connect_db_override" <<YAML
services:
  db:
    ports:
      - "127.0.0.1:${CONNECT_LOCAL_DB_PORT:-}:5432"
YAML
  connect_db_compose=(docker compose -p "$project" -f "$connect_db_root/connect/docker-compose.yml"
    -f "$connect_db_override")
  "${connect_db_compose[@]}" up -d --wait db >&2
  local address
  address=$("${connect_db_compose[@]}" port db 5432)
  export DATABASE_URL="postgresql://connect:connect_local_only@127.0.0.1:${address##*:}/connect"
}

connect_db_stop() {
  if [[ ${#connect_db_compose[@]} -gt 0 ]]; then
    "${connect_db_compose[@]}" down -v >/dev/null 2>&1 || true
    connect_db_compose=()
  fi
  if [[ -n "$connect_db_override" ]]; then
    rm -f "$connect_db_override"
    connect_db_override=
  fi
}
