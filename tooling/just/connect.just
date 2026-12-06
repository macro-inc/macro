# Macro Connect (connect/tooling/AGENTS.md). Run from the repository root in
# `nix develop`; each recipe calls the script CI calls.

# Connect's Rust tests on a fresh Postgres 17 (or CONNECT_DATABASE_URL); args go to nextest.
connect-test *args:
    connect/tooling/test.sh "$@"

# The mock-vendor stack: check (default) or up [app ...].
connect-local mode="check" *apps:
    connect/tooling/local.sh "$@"

# Connect + mocks on the host for a stack started with CONNECT_LOCAL=true (--instance <name>).
connect-for-stack *args:
    {{ xtask }} connect-for-stack "$@"

# The runner against local Connect (local, local-acceptance) or dev (dev); reads real vendors.
connect-integration target="local":
    connect/tooling/integration.sh "$@"

# Every `connect bug:` test must still fail; args go to nextest.
connect-known-bugs *args:
    connect/tooling/known-bugs.sh "$@"

# The bun tools' tests.
connect-tooling-test:
    bun test ./connect/tooling

# Connect's offline query data (crates/connect_store/.sqlx); --check verifies it.
connect-prepare-db *args:
    connect/tooling/prepare-db.sh "$@"
