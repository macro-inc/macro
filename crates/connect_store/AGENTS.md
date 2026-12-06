# connect_store

## What it is

Connect's own Postgres: `migrations/`, the pool settings, and the adapters that
implement every context's storage port (`PostgresRepository`, `PgAdminStore`,
`PgSlackHomeStore`). It defines no ports and no domain logic.

## Scope

- Owns: every SQL query Connect runs, its schema, and its own query cache
  (`.sqlx/`), the one crate-local cache in the workspace (CS-09 exception).
- Not here: the ports themselves → each context's `domain`.
- Depends on every context crate without default features (domain only).

## Compile-time queries

- Connect's database is not the workspace's `DATABASE_URL` (MacroDB), so
  `build.rs` always compiles the query macros offline from this crate's
  `.sqlx`, whatever the environment says (root `just prepare_db` included).
  `CONNECT_STORE_SQLX_PREPARE=1` turns that off, for preparing only.
- Prepare after any query or migration change, against a Postgres 17 with
  `migrations/` applied (`just connect-prepare-db`, where present, does it all):
  `cd crates/connect_store && CONNECT_STORE_SQLX_PREPARE=1 SQLX_OFFLINE=false
  DATABASE_URL=<db> cargo sqlx prepare -- --all-features` (`--check` before
  `--` verifies). sqlx 0.9's `database-url-var` replaces `build.rs` later.

## Checks

- `DATABASE_URL=<a Postgres you may create databases on> cargo nextest run -p
  connect_store -p connect_server`; each test makes its own database from
  `template0`. The prepare command with `--check`; clippy with `-D warnings`.

## Gotchas

- `cargo sqlx prepare` without `CONNECT_STORE_SQLX_PREPARE=1` finds no
  queries and empties `.sqlx`. Never prepare with `--tests`.
- A new migration means re-preparing: the cache holds the column types.
- sqlx can infer the nullable side of a `LEFT JOIN` as NOT NULL; `query_as!`
  into an `Option` still compiles, then fails on a NULL. Every column read into
  an `Option` carries `AS "name?"`; a non-null aggregate `AS "name!"`.
- Test code (`test.rs` files, `test_support`, `PostgresRepository::grant`)
  stays on runtime queries, so the cache holds production queries only.
- SQL run from two call sites lives once in `queries/*.sql`, read with
  `query_file!` / `query_file_as!`.
- Migrations are frozen as applied: add a new one, never edit one.
- `test-support` carries `TestDatabase` and seed rows for `connect_server`.
