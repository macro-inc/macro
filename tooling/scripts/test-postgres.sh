#!/usr/bin/env bash
# A PostgreSQL server dedicated to this checkout, for `#[sqlx::test]`, `query!`
# and migrations, configured the way CI configures its test server
# (docs/development/database.md, "Dedicated test server").
#
#   tooling/scripts/test-postgres.sh [start]  start (or reuse) it, migrate macrodb
#                                             and template1, print the exports
#   tooling/scripts/test-postgres.sh url      print the exports of a running one
#   tooling/scripts/test-postgres.sh stop     remove the container and its data
#
# `start` and `url` print only shell exports on stdout, so
# `eval "$(tooling/scripts/test-postgres.sh)"` points DATABASE_URL at it.
# Progress goes to stderr. Docker picks a free loopback port, so checkouts
# running side by side never collide, and nothing touches the shared
# `just run_dbs` server on 5432.
set -euo pipefail

ROOT_DIR="$(\cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
IMAGE="pgvector/pgvector:pg18"
LABEL="com.macro.test-postgres.checkout=${ROOT_DIR}"
NAME="macro-test-pg-$(basename "$ROOT_DIR" | tr -c 'a-zA-Z0-9_.-' '-' | cut -c1-40)-$(printf '%s' "$ROOT_DIR" | sha1sum | cut -c1-8)"

log() { echo "test-postgres: $*" >&2; }

container() {
  docker ps -a --filter "label=${LABEL}" --format '{{.Names}}' | head -n1
}

port_of() {
  # `docker port` prints e.g. 127.0.0.1:49162; an unpublished port prints nothing.
  docker port "$1" 5432/tcp 2>/dev/null | sed -n 's/^127\.0\.0\.1://p' | head -n1
}

exports() {
  local port
  port="$(port_of "$1")"
  if [[ -z "$port" ]]; then
    log "container $1 has no loopback port for 5432; run '$0 stop' and start again"
    exit 1
  fi
  echo "export DATABASE_URL=postgres://user:password@127.0.0.1:${port}/macrodb"
  echo "unset SQLX_OFFLINE"
}

wait_ready() {
  local _
  for _ in $(seq 1 60); do
    if docker exec "$1" pg_isready -q -U user -d macrodb 2>/dev/null; then
      return 0
    fi
    sleep 1
  done
  log "container $1 did not become ready in 60s; see 'docker logs $1'"
  exit 1
}

migrate() {
  local url="$1"
  if ! command -v sqlx >/dev/null 2>&1; then
    log "sqlx is not on PATH; running the migrations inside nix develop"
    nix develop "$ROOT_DIR" --command "$0" migrate "$url"
    return
  fi
  log "migrating macrodb and template1"
  (
    cd "$ROOT_DIR/crates/macro_db_client"
    sqlx migrate run --database-url "$url"
    # Every #[sqlx::test] database is cloned from template1 and starts migrated.
    sqlx migrate run --database-url "${url%/macrodb}/template1"
  ) >&2
}

start() {
  if ! command -v docker >/dev/null 2>&1; then
    log "docker is required"
    exit 1
  fi
  local name
  name="$(container)"
  if [[ -n "$name" ]]; then
    if [[ "$(docker inspect -f '{{.State.Running}}' "$name")" != "true" ]]; then
      log "restarting $name"
      docker start "$name" >/dev/null
    else
      log "reusing $name"
    fi
  else
    name="$NAME"
    log "starting $name ($IMAGE)"
    # Settings mirror CI's test server (configure_postgres.sh): a raised lock
    # limit for replacing pre-migrated schemas, connections for parallel tests,
    # durability off since the data is disposable, and shared memory beyond
    # docker's 64MB default for parallel migrations.
    docker run -d --name "$name" --label "$LABEL" \
      -e POSTGRES_USER=user -e POSTGRES_PASSWORD=password -e POSTGRES_DB=macrodb \
      --shm-size=2g -p 127.0.0.1::5432 \
      "$IMAGE" postgres \
      -c max_connections=600 -c max_locks_per_transaction=8192 \
      -c shared_preload_libraries=pg_stat_statements \
      -c fsync=off -c synchronous_commit=off -c full_page_writes=off \
      -c max_wal_size=4GB -c checkpoint_timeout=30min >/dev/null
  fi
  wait_ready "$name"
  local url
  url="$(exports "$name" | sed -n 's/^export DATABASE_URL=//p')"
  [[ -n "$url" ]] || exit 1
  migrate "$url"
  log "ready: $url"
  exports "$name"
}

case "${1:-start}" in
  start) start ;;
  url)
    name="$(container)"
    if [[ -z "$name" ]]; then
      log "no test server for this checkout; run '$0 start'"
      exit 1
    fi
    exports "$name"
    ;;
  stop)
    name="$(container)"
    if [[ -n "$name" ]]; then
      docker rm -f -v "$name" >/dev/null
      log "removed $name"
    else
      log "no test server for this checkout"
    fi
    ;;
  migrate) migrate "${2:?database url}" ;;
  *)
    echo "usage: $0 [start|url|stop]" >&2
    exit 2
    ;;
esac
