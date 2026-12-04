# cache-wasm

## What it is

Part of the web client's shared infrastructure: the browser-only
wasm-bindgen shell exposing `cache-core` + `cache-turso` + `turso-opfs` as a
`CacheEngine` JS class to the web worker glue in
`apps/web/src/lib/graphql-cache/`.

## Start here

- `src/shell.rs`: the `CacheEngine` wasm-bindgen class — translates JS calls
  into `cache-core` engine calls behind an async mutex.
- `src/shell/people.rs`: scoped person-context state/update/search, bounded label-reference reads and local Turso SQL (`peopleReadSql`) under the same engine lock; `shell/test/people.rs` exercises the real browser ABI and stale-generation rejection.
- `src/shell/salvage.rs`: the copy of the mutation queue that a wipe leaves behind (`wipe_keeping_queue`, `Crossing`). Every wipe that is not asked for goes through it, except of a database one of whose files is gone, which can give up no queue (`doubt` notes it), and of one that was just made and does not open. `queueLossTold` is what removes a noted loss; `destroyCache` and `physicalReset` delete the copy as well.
- `src/shell/sync.rs`: the streamed sync's surface for the engine worker's driver (`worker/sync-driver.ts`): `syncBegin` (replaces a run left behind; the driver runs one at a time), `syncFeed`, `syncApplyNext`, `syncFinish`, `syncAbort`, `syncFence`, and `syncLanes` (every lane's saved state, read for the app's sync debug view; it never touches the run). Failures carry `cacheSyncFailure` (`aborted`, `stream`) and, for a stream failure, `cacheSyncFailureClass`; a failed `syncFinish` resolves with `class`. Hooks are the adapter's `SoupSyncHooks` with `performance.now()` as the run's clock.
- `src/query_telemetry.rs`: the slow-query and capped-checkpoint callbacks exposed to JS (`setSlowQueryCallback`), each with the OPFS writes and flushes it made (a slow query also with its template text the first time its fingerprint is reported; `cache-turso`'s `src/sql.rs` says which statements may send it), and `storageIoTotals` (COMMITs and OPFS I/O since the worker started).
- `open_cache_inner` in `src/shell.rs`: opens the OPFS database and adopts the worker's schema (`TursoStorage::adopt_schema` with the Soup projection inputs) before anything reads; a tier that fails or runs out of space resets the cache logically, and a corrupt file, an uncertain write or a cache that cannot even reset is wiped keeping its queue (`adopted_engine`), whose copy brings its stored schema, and adopted again, and the open result carries the tier and counts for `cache.schema.*` telemetry.
- `writeAttachmentFacts` in `src/shell.rs`: one batch of the Mail attachment facts an older cache lacks (`ran` false when none was left), which the engine worker writes as idle work before the WAL copy (`runIdleAttachmentFacts` in `worker-core.ts`); until the last batch the Mail filters reading them compile as unsupported.
- `checkpointIfDue` in `src/shell.rs`: cache-turso's idle WAL copy, called by the engine worker once it has been quiet after a request that can write (`scheduleIdleCheckpoint` in `apps/web/src/lib/graphql-cache/worker/worker-core.ts`).
- `flushWal` in `src/shell.rs`: flushes the WAL when a cache COMMIT left it unflushed (the browser connection runs `synchronous = NORMAL`), called by the engine worker 250 ms after the last request, 2 s after the first unflushed write, or before it reads the storage generation (`scheduleWalFlush` in `worker-core.ts`). A failure latches a physical reset.
- `prepareHydrate`/`commitHydrate` and `prepareWrite`/`commitWrite` in `src/shell.rs`: `hydrateQuery` and `writeQuery` in slices (`PreparedWrite`), so the engine worker can answer reads between them (`hydrate` and `writeQuery` in `worker-core.ts`); `writeQuery` itself is a prepare and a commit. The commit writes as a `hydrateQuery` or `writeQuery` issued at commit time: it reads the projections again when the WAL position moved or a clear, reset or authority transition marked them stale. The prepare normalizes the response once (a query write for its registration) and reads the rows it sets itself; `stepWrite` runs one projection pass (`WritePasses::step`: notifications, Mail, properties) and resolves whether one ran, and stops once the WAL position moved, leaving the commit to read them again whole. `stageWrite` and the commit run any passes left first, so a host that never steps behaves as before. `stageWrite` between them computes the write while it only reads (`Engine::stage_hydrate` or `Engine::stage_write` in cache-core), and the commit writes that staged write as it is while the WAL position and the engine (`staged_hydrate_current`, `staged_write_current`) are unchanged; otherwise it runs the write whole. Only the commit writes the response, so a close, a crash or a latched reset between slices leaves the cache without it (`shell/test/prepared_write.rs`); the one write before it is the first pass finishing a pending Mail attachment backfill (`WritePasses`), which holds on its own. A write that resets the cache for another account forgets the salvaged queue at its commit (`forgets_salvage`), so a stop before it keeps the account's queue-loss marker.
- `src/shell/authority.rs`: durable policy transitions and interrupted CRM retirement. The shared TS worker compares response generations before writes; queued enqueue/settlement require an explicit generation and call the shared core `_in_generation` methods under the WASM engine lock so stale commands settle without copied snapshots while retaining fresh query revalidations. Reads do not request proof. `tests/authority.rs` covers first-proof offline preservation and reads normalized records after stale-generation enqueue/settlement through real OPFS. Coordinator protocol 18 carries the generation independently of existing hydration/person scopes.
- `apps/web/src/lib/graphql-cache/`: the JS/TS worker that owns this engine.

## Scope

- Owns: the wasm boundary — operation-id interning (`"{clientId}:{urqlKey}"` →
  internal `u64`), Promise-based method signatures, and composing `soup-filter-cache-adapter`
  at the browser composition edge.
- Not here: cache engine logic → `crates/client/cache-core`; Soup-specific
  projection policy → `soup_filter_cache_adapter`, `soup_filter_projection`
  (composed here, not reimplemented); OPFS storage → `crates/client/cache-turso`,
  `crates/client/turso-opfs`.

## Boundaries

- Depends on: `cache-core` (all targets), `cache-turso`/`turso-opfs`/
  `soup-filter-cache-adapter` (wasm32 target only).
- Used by: `apps/web` only, through the generated wasm-bindgen glue — no other
  Rust crate depends on this one.

## Recipes

- Expose a new engine capability to JS: implement it in `cache-core` first →
  add the wasm-bindgen method in `src/shell.rs` → update the TS caller in
  `apps/web/src/lib/graphql-cache/`.

## Checks

- Off-wasm: `cargo test -p cache-wasm` compiles the empty non-wasm shell only.
- Real coverage is wasm32: `cargo test --target wasm32-unknown-unknown -p cache-wasm`
  (see `crates/client/turso-opfs/README.md` for the `wasm-bindgen-test` pattern
  this crate also follows).
- `shell/test/schema_cost.rs` (ignored) times each schema change tier on a storage-13 database served at `/bench-data/stored.turso` (copy it to `crates/client/cache-wasm/bench-data/`, which git ignores; the native `schema_cost` test writes one with `CACHE_SCHEMA_OUT`): run the wasm tests in release with `--include-ignored schema_cost`; `CACHE_SCHEMA_RUNS` at build time sets the run count.

## Gotchas

- Keep first account binding without a stored policy generation-neutral, including after reopening OPFS; policy-bearing binding and account replacement retain the shared core's fence.

- Preserve successful hydration and write replies when optional window-proof
  computation fails; empty proofs retain broad invalidation after the durable write.
- Pass the existing entity-filter `baseline` to Mail pagination too; `retainedKeys`
  tells the frontend which server rows still lack canonical local metadata.

- Mail profiles v5/v6 require the corresponding native engine for offline behavior.
  The server emits v5 only after explicit HTTP/WS capability negotiation; unadvertised
  clients receive v2 so old engines retain durable offline draft admission.

- Email send persistence and cancellation belong to the frontend email journal, not the normalized cache or its mutation queue.

- Person search uses the shared core's indexed policy-8 name/list/recency reader; reference evidence keeps its independent policy-4 contract. Ordinary title search retains its bounded scorer. Browser parity coverage lives in `cache-turso/tests/web.rs`.
- Hydration forwards an optional shared-core `HydrationScope`; stale pages reject before persistence without changing identity. `shell/test/hydration_scope.rs` covers the real browser ABI. Coordinator protocol 17 also carries contact snapshots/reconciliation and local people SQL without dropping hydration/person-policy scopes. Missing sync, SQL or reference support is independent of existing person search support; none may fall back to directory enumeration, unguarded contact writes or remote SQL. `contactSnapshot` captures admission before fetching; `contactReconcile` publishes ordinary committed invalidations for removals. Contact hydration must forward `HydrationScope.contactFence` unchanged.
- The engine is guarded by an async mutex so overlapping JS calls serialize
  instead of causing reentrancy — don't bypass it with a second entry point.
- Compiles to an empty shell off-wasm specifically so plain `cargo test` across
  the workspace stays green; don't make the non-wasm cfg path do real work.

## Related

- Rules: `.agents/rules/rust/architecture.md`
