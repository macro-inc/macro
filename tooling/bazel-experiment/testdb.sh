#!/usr/bin/env bash
# Postgres and Redis for `bazel test`, set up as CI's test job sets them up
# (code_check_cloud_storage.rs): pgvector/pgvector:pg14 tuned by
# configure_postgres.sh, with macrodb and template1 migrated, and redis:7.
#
#   tooling/bazel-experiment/testdb.sh up     start and migrate, print the flags
#   tooling/bazel-experiment/testdb.sh flags  print the bazel flags
#   tooling/bazel-experiment/testdb.sh down   remove both containers
#
# The flags compile test binaries against the live database (--config=testdb,
# SQLX_OFFLINE off as the Rust guardrails ask for tests; libraries stay offline)
# and give tests the URLs. Postgres keeps its data on a tmpfs.
set -euo pipefail

name=${TESTDB_NAME:-bazel-experiment-testdb}
pg_port=${TESTDB_PG_PORT:-55434}
# CI's Redis port: some tests connect to redis://127.0.0.1:6379 directly.
redis_port=${TESTDB_REDIS_PORT:-6379}
url="postgres://user:password@127.0.0.1:${pg_port}/macrodb"
repo=$(git -C "$(dirname "$0")" rev-parse --show-toplevel)

flags() {
  echo "--config=testdb --define=DATABASE_URL=${url}" \
    "--test_env=DATABASE_URL=${url}" \
    "--test_env=REDIS_URI=redis://127.0.0.1:${redis_port}" \
    "--test_env=REDIS_URL=redis://127.0.0.1:${redis_port}"
}

case "${1:-}" in
up)
  docker run -d --name "${name}-pg" \
    -e POSTGRES_USER=user -e POSTGRES_PASSWORD=password -e POSTGRES_DB=macrodb \
    -p "127.0.0.1:${pg_port}:5432" --shm-size 1g \
    --tmpfs /var/lib/postgresql/data:size=32g \
    pgvector/pgvector:pg14 \
    -c fsync=off -c synchronous_commit=off -c full_page_writes=off \
    -c max_wal_size=4GB -c checkpoint_timeout=30min \
    -c max_locks_per_transaction=8192 -c max_connections=600 >/dev/null
  docker run -d --name "${name}-redis" -p "127.0.0.1:${redis_port}:6379" redis:7 >/dev/null
  until docker exec "${name}-pg" pg_isready -h 127.0.0.1 -U user -d macrodb >/dev/null 2>&1; do
    sleep 1
  done
  # The image's entrypoint restarts the server once after initdb.
  until psql "$url" -Atc 'select 1' >/dev/null 2>&1; do sleep 1; done
  (cd "$repo/crates/macro_db_client" &&
    sqlx migrate run --database-url "$url" &&
    sqlx migrate run --database-url "${url%/macrodb}/template1")
  flags
  ;;
flags) flags ;;
down)
  docker rm -f "${name}-pg" "${name}-redis" >/dev/null
  ;;
*)
  echo "usage: $0 up|flags|down" >&2
  exit 2
  ;;
esac
