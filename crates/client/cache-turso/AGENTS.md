# cache-turso

## What it is

The web client's on-device cache storage: the Turso (embedded SQLite) adapter
for `cache-core`'s normalized GraphQL cache, native for tests and Tauri,
OPFS-backed on wasm32. It is the single physical-disk commit point.

## Start here

- `src/storage.rs`: `TursoStorage`, the `cache_core::store::Storage` impl.
- `src/driver.rs`: connections, transactions, checkpoints and WAL flushes.
- `src/sql.rs`: `Template`, `crate::sql!` and `UnreportedSql`.
- `src/key.rs`: the frozen compound-key schema.
- `src/storage/migration.rs`, `src/storage/schema_store.rs`: storage upgrade
  steps and GraphQL schema adoption.
- `tests/storage_conformance.rs`: the suite every storage backend passes.

## Scope

- Owns: `cache-core`'s `Storage` trait on a real Turso database.
- Not here: engine logic → `crates/client/cache-core`; the wasm host →
  `crates/client/cache-wasm`; email send journals → the web frontend.

## Recipes

- Add a storage operation: `src/storage.rs` → `tests/storage_conformance.rs`
  and the `tests/web.rs` wasm suite.
- Add a table derived from records: register it in `DERIVED_STORES`.

## Checks

- `cargo test -p cache-turso`
- Scale runs: `--release` with `--test people_sql`, `contacts`, `people` or
  `search` and `-- --ignored --nocapture`; see [Tests](../README.md#tests).
- After upgrade-step changes:
  `cargo test --release -p cache-turso --lib generated_chains_long_run -- --ignored`.
- OPFS: `tests/web.rs` with `--features browser-test-hooks`, through the
  [browser runner](../turso-opfs/README.md#repeatable-verification).

## Gotchas

- The key schema and payload encoding are frozen. An incompatible or uncertain
  file is classified for physical reset, never silently migrated or redirected.
- Bumping `STORAGE_SCHEMA_VERSION` needs a step in `src/storage/migration.rs`
  (one transaction each) with frozen SQL, never the current schema constants,
  and a test in `src/storage/test/migration.rs`. Browser database names embed
  the version, so a browser opens a new file instead.
- A schema change drops rows logically: keep identity and authority records,
  `mutation_queue` and `meta`. A new table or meta key the queue depends on
  goes in `SalvagedQueue` (`src/storage/queue_salvage.rs`).
- Changing `CREATE_SCHEMA` changes `FRESH_SCHEMA_DIGEST`;
  `used_database_reopens_with_the_pinned_schema_digest` prints the new value.
- Never let a restart or truncate checkpoint copy frames: Turso restarts the
  log before the database file is synced. Queue writes are `Durable`; cache
  writes are `Cache` and wait for `flush_wal` (`src/storage/test/durability.rs`).
- Every statement is a `Template` built from `&'static str` fragments; values
  stay bound. SQL embedding outside text runs as `UnreportedSql`. Never leak a
  `String` to get a `&'static str` (ast-grep enforced).
- Turso's parser refuses expressions nested past depth 100: prepare through
  `driver::prepare_unless_refused` and fall back; don't estimate depth.
- Never drive a long value list with `f.value IN (...)` over `exact_facts`;
  seek `exact_facts_lookup_idx` per value from a `VALUES` table.
- Search decodes one row at a time and lets core copy only winners; never
  collect text results or add a final SQL `LIMIT`. Prefilter in Rust, not with
  Turso's slow `LIKE`.
- Pin the plans Turso's planner gets wrong (`records_contacts_cover_idx`, fact
  joins on primary keys); unhinted, they go quadratic at 100k records.
- Streamed-sync lane state describes cached records: every path that drops
  records drops its lane rows too (`src/storage/sync.rs`).
- Mail attachment kinds backfill after open; while `backfilling` reports
  `mail-attachment`, hosts answer queries reading them from the server.

## Related

- [graphql-cache README](../README.md): storage upgrades, schema changes, WAL
  checkpoints and flushes, slow SQL telemetry, streaming search.
- Rules: `.agents/rules/rust/architecture.md` · Skill: `cache-query-review`
