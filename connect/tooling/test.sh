#!/usr/bin/env bash
# Connect's Rust tests: every connect_* package (packages.sh) under nextest, on
# a throwaway Postgres 17 (lib/db.sh) or the server CONNECT_DATABASE_URL names.
# Arguments go to `cargo nextest run`. The fuzz tests read CONNECT_FUZZ_SEED
# and CONNECT_FUZZ_ITERS from the environment.
#
#   connect/tooling/test.sh [nextest args ...]     (just connect-test)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
cd "$root"
# shellcheck source=lib/db.sh
source "$here/lib/db.sh"
trap connect_db_stop EXIT

packages=()
while IFS= read -r package; do packages+=(-p "$package"); done < <("$here/packages.sh")
[[ ${#packages[@]} -gt 0 ]] || { echo "no connect_* packages in the workspace" >&2; exit 1; }

connect_db_start test
# Macro crates compile their query macros from the repository's .sqlx, not
# from this database.
export SQLX_OFFLINE=${SQLX_OFFLINE:-true}
cargo nextest run "${packages[@]}" --all-features --locked "$@"
