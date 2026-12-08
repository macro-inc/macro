# cache-turso

The web client's on-device cache storage: the Turso (embedded SQLite) adapter
for `cache-core`'s normalized GraphQL cache, native for tests and Tauri,
OPFS-backed on wasm32, and the single physical-disk commit point. Upgrades,
WAL checkpoints and slow-SQL telemetry: [graphql-cache README](../../clients/AGENTS.md).

## Checks

- A storage operation is covered by `tests/storage_conformance.rs` and the
  `tests/web.rs` wasm suite (OPFS: `--features browser-test-hooks`, through the
  [browser runner](../turso_opfs/README.md#repeatable-verification)).
- After upgrade-step changes: `cargo test --release -p cache-turso --lib
  generated_chains_long_run -- --ignored`. Scale runs: [Tests](../../clients/AGENTS.md#tests).

## Gotchas

- Run `clear_keeping_queue` with `Durability::Durable`: records, derived rows, queued-overlay retirement and the authority marker commit and flush together.

- The key schema and payload encoding are frozen. An incompatible or uncertain
  file is classified for physical reset, never silently migrated.
- Bumping `STORAGE_SCHEMA_VERSION` needs a one-transaction step in
  `src/storage/migration.rs` with frozen SQL (never the current constants) and
  a test in `src/storage/test/migration.rs`. Browser database names embed the
  version, so a browser opens a new file instead.
- A schema change drops rows logically: keep identity and authority records,
  `mutation_queue` and `meta`. A table or meta key the queue depends on goes in
  `SalvagedQueue` (`src/storage/queue_salvage.rs`). Changing `CREATE_SCHEMA`
  changes `FRESH_SCHEMA_DIGEST`; the test
  `used_database_reopens_with_the_pinned_schema_digest` prints the new value.
- Never let a restart or truncate checkpoint copy frames: Turso restarts the
  log before the database file is synced. Queue writes are `Durable`; cache
  writes are `Cache` and wait for `flush_wal`.
- Every statement is a `Template` of `&'static str` fragments with bound
  values; SQL embedding outside text runs as `UnreportedSql`. Never leak a
  `String` to get a `&'static str` (ast-grep enforced).
- Turso's parser refuses expressions nested past depth 100: prepare through
  `driver::prepare_unless_refused` and fall back; don't estimate depth.
- Never drive a long value list with `f.value IN (...)` over `exact_facts`;
  seek `exact_facts_lookup_idx` per value from a `VALUES` table. Pin the plans
  Turso gets wrong (`records_contacts_cover_idx`, fact joins on primary keys);
  unhinted, they go quadratic at 100k records.
- Search decodes one row at a time and lets core copy only winners; never
  collect text results or add a final SQL `LIMIT`. Prefilter in Rust, not with
  Turso's slow `LIKE`.
- Every path that drops records drops their streamed-sync lane rows too.
  Derived tables register in `DERIVED_STORES`.
- While `backfilling` reports `mail-attachment`, hosts answer queries reading
  attachment kinds from the server.
- Storage 15 adds the channel tables (`upgrade_14_to_15`; [channel timeline cache](../../../docs/architecture/channel-timeline-cache.md)); their page reads stay on `channel_timeline_scan_idx`.
