set -euo pipefail

# Starts each guard probe on an empty Postgres and Redis: drops every
# database the last commit's tests and migrations made, and template1, which
# `just setup_test_template` migrated to that commit's schema, then empties
# Redis.
service() {
  local id
  id="$(docker ps --format '{{.ID}} {{.Image}}' | awk -v image="$1" '$2 == image { print $1; exit }')"
  if [ -z "$id" ]; then
    echo "$1 service container not found" >&2
    exit 1
  fi
  echo "$id"
}
postgres="$(service pgvector/pgvector:pg14)"
redis="$(service redis:7)"
docker exec -i "$postgres" psql -v ON_ERROR_STOP=1 -q -U user -d postgres <<'SQL'
SELECT format('DROP DATABASE %I WITH (FORCE)', datname)
FROM pg_database
WHERE datname NOT IN ('postgres', 'template0', 'template1') \gexec
ALTER DATABASE template1 WITH IS_TEMPLATE false;
DROP DATABASE template1 WITH (FORCE);
CREATE DATABASE template1 TEMPLATE template0 IS_TEMPLATE true;
SQL
docker exec "$redis" redis-cli FLUSHALL >/dev/null
