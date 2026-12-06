set -euo pipefail
if [[ ! -d crates/connect_store/.sqlx ]]; then
  echo "::notice::crates/connect_store/.sqlx does not exist yet, so there is no query data to check"
  exit 0
fi
just connect-prepare-db --check
