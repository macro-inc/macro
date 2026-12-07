---
name: pattern-sqlx
description: "How MacroDB (PostgreSQL) code is written here, with SQLx. Load before adding or changing a table, migration, query, repository, transaction, or database test in Rust; when a build fails on the `.sqlx` cache; or when choosing between the read replica and the primary."
---

# Postgres pattern

One PostgreSQL database, MacroDB, reached through SQLx from Rust. Each domain
crate owns its tables and reaches them only from its `outbound/` repository.
The procedure (commands, cache refresh, recovery) lives in the
[database guide](../../../docs/development/database.md); this skill is the map.

## Role model

`crates/accounts/user_api_key` (`outbound/src/pg_user_api_keys_repo.rs`): a repository
behind a domain port, `query!` macros only, typed errors (CS-56), and
`#[sqlx::test]` coverage with fixtures.

Don't copy: query modules in `crates/macro_db/macro_db_client` (shared queries outside
their owning domain, CS-23).

## How we do it

- **Schema.** Migrations live in `crates/macro_db/macro_db_client/migrations/` and are
  created with `sqlx migrate add -t --source crates/macro_db/macro_db_client/migrations <name>`
  from the repository root, never by hand-writing a timestamp. Without `-t`,
  SQLx numbers the file last+1, which can collide with a newer migration on `main`. Apply locally with
  `just crates/macro_db/macro_db_client/migrate_db`. `macro_db_migrator::MACRO_DB_MIGRATIONS`
  is the migrator tests and services embed.
- **Queries.** `sqlx::query!`, `query_as!`, `query_scalar!` (compile-time
  checked). The function forms are banned by `clippy.toml`; `QueryBuilder` is for
  SQL that is genuinely dynamic (bulk inserts, optional filters), with every value
  bound by `push_bind` and identifiers from an allowlist.
- **Cache.** One `.sqlx/` directory at the workspace root, refreshed with
  `nix develop --command just prepare_db` and committed with the query change.
  Offline builds (`SQLX_OFFLINE=true`) use it; tests never do.
- **Repositories.** A `Pg<Thing>Repo` in `outbound/src/` implements a domain
  port and holds the `PgPool`. New domain logic gets its own crate; do not grow
  `macro_db_client` (CS-23). Shared tables such as `entity_access` are written
  only through their owner (CS-27).
- **Transactions** start and commit inside one repository method
  (`let mut tx = self.pool.begin().await?; … tx.commit().await?`). The domain
  never sees a transaction. Side effects (Kafka, SQS, HTTP) happen after the
  commit, from committed state.
- **Replica or primary.** `readonly_pool::ReadOnlyPool` types a pool that points
  at the read replica (Soup, search, GraphQL lists). Replica lag is seconds; a
  read that must see the caller's own write (read-after-create) uses the primary.
- **Claims and leases.** Work tables claimed by several workers use
  `SELECT … FOR UPDATE SKIP LOCKED` with a bounded `LIMIT`; see
  [pattern-background-jobs](../pattern-background-jobs/SKILL.md).

## Copy from

| Need | File |
| --- | --- |
| Small repo with transactions | `crates/comms/channel_labels/outbound/src/pg_channel_labels_repo.rs` |
| Repo behind a port, typed errors (CS-56 model) | `crates/accounts/user_api_key/outbound/src/pg_user_api_keys_repo.rs` |
| Replica-backed reads | `crates/search/soup/soup/outbound/src/pg_soup_repo.rs` |
| `SKIP LOCKED` claim | `crates/ai/routines/scheduled_action/outbound/src/pg_event_run_repo.rs` |
| DB test with SQL fixtures | `crates/testing/backend_integration_tests/tests/access_requests/workflow.rs` + `tests/fixtures/*.sql` |

## Rules

- [`rust/db.md`](../../rules/rust/db.md): UUIDv7 ids (CS-01), idempotent
  `ON CONFLICT` (CS-02), keys, `user_id`, cascades, indexes, macros (CS-08),
  root cache (CS-09), rolling-deploy-safe migrations (CS-70).
- [`rust/guardrails.md`](../../rules/rust/guardrails.md): `SQLX_OFFLINE` unset
  for tests, no `--tests` on prepare, never hand-edit `.sqlx/query-*.json`.
- [`rust/architecture.md`](../../rules/rust/architecture.md): no SQL in inbound
  (CS-53), owners only (CS-27).
- [Compatible migrations](../../../docs/development/database.md#compatible-migrations):
  migrations deploy before services; drop a column only after its last reader is
  deployed.

## Before you commit a query

1. Write it with the [`query-writing`](../query-writing/SKILL.md) skill and keep
   its `EXPLAIN (ANALYZE, BUFFERS)`.
2. Security pass on every changed query:
   - no `format!`, concatenation, or user input in SQL text; values are binds;
   - dynamic identifiers, sort keys, and directions come from an allowlist;
   - tenant, team, or user predicates are present where the domain needs them;
   - `UPDATE`/`DELETE`/`ON CONFLICT` predicates are scoped to what the caller owns;
   - select only the columns the caller returns.
3. `just prepare_db` (snapshot `.sqlx` first; a failed prepare deletes entries),
   then restore unrelated `.sqlx` deletions before committing.
4. Before the push, the [`review`](../review/SKILL.md) skill runs
   [`query-review`](../query-review/SKILL.md) and, for a migration,
   [`migration-review`](../migration-review/SKILL.md).

## Gotchas

- Quote camelCase legacy identifiers and alias to the Rust field:
  `SELECT "userId" AS user_id FROM "Chat"`. Read the schema with the
  [`dump-schema`](../dump-schema/SKILL.md) skill instead of guessing spelling.
- `just prepare_db` uses Just's `DATABASE_URL` variable (default
  `localhost:5432`); exporting the env var does not change it. Use
  `just --set DATABASE_URL … prepare_db`.
- Test databases may arrive pre-migrated from `template1`; a test that builds its
  own schema (`migrations = false`) drops and recreates `public` first.
- New entity tables are named `<kind>_entities`
  ([`pattern-database`](../pattern-database/SKILL.md)).
- `vendor/sqlx-postgres` patches a dropped-begin bug; see
  [Rust development](../../../docs/development/rust.md#sqlx-postgres).

## Test

`#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS", fixtures("…"))]` gives each test
a fresh database; run `cargo test -p <package>` with `SQLX_OFFLINE` unset against
the local Postgres (`just run_dbs -d && just setup_test_envs && just setup_macrodb`).
See [pattern-testing](../pattern-testing/SKILL.md).
