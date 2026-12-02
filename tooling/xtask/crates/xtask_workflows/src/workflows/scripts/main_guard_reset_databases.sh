set -euo pipefail

# Starts each guard probe on an empty Postgres: drops every database the last
# commit's tests and migrations made, and template1, which `just
# setup_test_template` migrated to that commit's schema.
postgres="$(docker ps --format '{{.ID}} {{.Image}}' | awk '$2 == "pgvector/pgvector:pg14" { print $1; exit }')"
if [ -z "$postgres" ]; then
  echo "pgvector/pgvector:pg14 service container not found" >&2
  exit 1
fi
docker exec -i "$postgres" psql -v ON_ERROR_STOP=1 -q -U user -d postgres <<'SQL'
SELECT format('DROP DATABASE %I WITH (FORCE)', datname)
FROM pg_database
WHERE datname NOT IN ('postgres', 'template0', 'template1') \gexec
ALTER DATABASE template1 WITH IS_TEMPLATE false;
DROP DATABASE template1 WITH (FORCE);
CREATE DATABASE template1 TEMPLATE template0 IS_TEMPLATE true;
SQL
