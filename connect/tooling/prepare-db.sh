#!/usr/bin/env bash
# Connect's offline query data: migrate a Postgres 17 (lib/db.sh) with the
# store crate's migrations, then `cargo sqlx prepare` in that crate, which
# writes its own .sqlx. Arguments go to `cargo sqlx prepare` (--check verifies
# instead of writing).
#
#   connect/tooling/prepare-db.sh [--check]     (just connect-prepare-db)
#
# CONNECT_STORE_SQLX_PREPARE=1 lets the crate's build script compile its
# queries online; without it, prepare finds no queries and empties .sqlx.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
cd "$root"
store=${CONNECT_STORE_DIR:-crates/connect_store}
if [[ ! -d "$store/migrations" ]]; then
  echo "no $store/migrations yet: Connect's store crate arrives with the crate split" >&2
  exit 2
fi
# shellcheck source=lib/db.sh
source "$here/lib/db.sh"
trap connect_db_stop EXIT
connect_db_start prepare
sqlx migrate run --source "$store/migrations"
(cd "$store" && CONNECT_STORE_SQLX_PREPARE=1 SQLX_OFFLINE=false cargo sqlx prepare "$@" -- --all-features)
