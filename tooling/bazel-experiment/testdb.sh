#!/usr/bin/env bash
# Postgres and Redis for `bazel test`, set up as CI's test job sets them up
# (code_check_cloud_storage.rs): pgvector/pgvector:pg14 tuned by
# configure_postgres.sh, with macrodb and template1 migrated, and redis:7.
#
#   tooling/bazel-experiment/testdb.sh up     start and migrate, print the flags
#                                             (needs psql and sqlx: nix develop)
#   tooling/bazel-experiment/testdb.sh flags  print the bazel flags
#   tooling/bazel-experiment/testdb.sh down   remove both containers
#
# Containers are named per checkout (TESTDB_NAME overrides). Redis needs host
# port 6379, so one checkout at a time can have them up.
#
# The flags compile test binaries against the live database (--config=testdb,
# SQLX_OFFLINE off as the Rust guardrails ask for tests; libraries stay offline)
# and give tests the URLs. Postgres keeps its data on a tmpfs.
set -euo pipefail

repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)
name=${TESTDB_NAME:-bazel-experiment-testdb-$(basename "$repo")}
pg_port=${TESTDB_PG_PORT:-55434}
# CI's Redis port: some tests connect to redis://127.0.0.1:6379 directly.
redis_port=${TESTDB_REDIS_PORT:-6379}
url="postgres://user:password@127.0.0.1:${pg_port}/macrodb"
containers=("${name}-pg" "${name}-redis")

# Waits up to 120 s for a command to succeed.
wait_for() {
  local deadline=$((SECONDS + 120))
  until "$@" >/dev/null 2>&1; do
    if [ "$SECONDS" -ge "$deadline" ]; then
      echo "testdb: timed out waiting for: $*" >&2
      return 1
    fi
    sleep 1
  done
}

running() {
  [ "$(docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null)" = true ]
}

flags() {
  # Only hand out URLs for this checkout's containers, not whatever else
  # listens on those ports.
  for c in "${containers[@]}"; do
    if ! running "$c"; then
      echo "testdb: $c is not running; run: $0 up" >&2
      return 1
    fi
  done
  echo "--config=testdb --define=DATABASE_URL=${url}" \
    "--test_env=DATABASE_URL=${url}" \
    "--test_env=REDIS_URI=redis://127.0.0.1:${redis_port}" \
    "--test_env=REDIS_URL=redis://127.0.0.1:${redis_port}"
}

case "${1:-}" in
up)
  # A failed start (a port in use, a migration error) removes what it started.
  for tool in psql sqlx; do
    command -v "$tool" >/dev/null || { echo "testdb.sh: $tool not on PATH (run in nix develop)" >&2; exit 1; }
  done
  trap 'docker rm -f "${containers[@]}" >/dev/null 2>&1' ERR
  docker run -d --name "${name}-pg" \
    -e POSTGRES_USER=user -e POSTGRES_PASSWORD=password -e POSTGRES_DB=macrodb \
    -p "127.0.0.1:${pg_port}:5432" --shm-size 1g \
    --tmpfs /var/lib/postgresql/data:size=32g \
    pgvector/pgvector:pg14 \
    -c fsync=off -c synchronous_commit=off -c full_page_writes=off \
    -c max_wal_size=4GB -c checkpoint_timeout=30min \
    -c max_locks_per_transaction=8192 -c max_connections=600 >/dev/null
  docker run -d --name "${name}-redis" -p "127.0.0.1:${redis_port}:6379" redis:7 >/dev/null
  wait_for docker exec "${name}-pg" pg_isready -h 127.0.0.1 -U user -d macrodb
  # The image's entrypoint restarts the server once after initdb.
  wait_for psql "$url" -Atc 'select 1'
  (cd "$repo/crates/macro_db_client" &&
    sqlx migrate run --database-url "$url" &&
    sqlx migrate run --database-url "${url%/macrodb}/template1")
  trap - ERR
  flags
  ;;
flags) flags ;;
down)
  docker rm -f "${containers[@]}" >/dev/null
  ;;
*)
  echo "usage: $0 up|flags|down" >&2
  exit 2
  ;;
esac
