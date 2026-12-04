# graphql_cache_plugin

## What it is

Native Tauri IPC adapter for the shared normalized GraphQL cache. Owns one
locked `cache-core` engine across webviews; cache policy lives in `cache-core`.

## Start here

- `src/commands.rs`: Tauri IPC entrypoints, schema adoption (`open_cache` /
  `graphql_cache_init_with_schema`), and change event fanout.
- `src/engine.rs` + `src/engine/access.rs`: engine locking, turn scheduling
  (foreground → background → warming hydrate → idle), and `lockWaitMs`/`lockHoldMs`
  timing.
- `src/engine/authority.rs`: durable CRM retirement and blanket response-generation
  fencing under the owner lock.
- `src/engine/people.rs`: explicit `graphql_cache_people_*` commands and local
  SQL reads.
- `src/engine/idle.rs`: idle Mail attachment backfill batches and passive WAL
  checkpoints (weak-ref waits, drained cleanly on `shutdown`).
- `src/sync.rs` + `src/engine/sync.rs`: native streamed sync task (`RunSlot`,
  `SyncStreamOpener`, `SoupSyncHooks`).
- `src/engine/commits.rs` + `src/engine/abandon.rs`: background-write conflict
  detection (`SUPERSEDED`) and `graphql_cache_abandon` for timed-out reads.

## Scope & boundaries

- Owns: native storage lifetime, command routing, turn/lock scheduling, IPC
  results, and event fanout.
- Not here: cache engine policy → `crates/client/cache-core`; Turso storage →
  `crates/client/cache-turso`; CRM retirement selection →
  `crates/soup_filter_cache_adapter`.
- Used by: `apps/web/src/lib/graphql-cache/host/tauri-host.ts`.

## Gotchas

- **OTA vs native binary compatibility:** OTA JS bundles cannot add native
  commands or policy. Register every new Tauri command in
  `../src-tauri/src/lib.rs` AND `apps/web/native-commands.json` (or make callers
  handle `Command … not found`). Keep separate command names when adding fields
  to strict DTOs (e.g., `graphql_cache_entity_filter_rows`,
  `graphql_cache_hydrate_scoped`) — never fall back to unscoped writes after a
  guarded failure.
- **Older bundle omission:** Preserve legacy compatibility when an older bundle
  omits `generation`, while rejecting stale supplied generations under the
  owner lock. Native build floors protect new bundles on old binaries, not old
  bundles on new binaries.
- **Lock & turn invariants:** Hold the owner lock across scoped hydration
  generation/identity/contact-fence checks and writes. Resume incomplete
  retirement before serving live-view reads. Publish cached authority only
  after atomic storage commit (never fail a committed write on post-commit I/O).
- **Queue state vs response generation:** Claim, defer, rollback, and queue
  inspection act on authored state and take no response generation; reads do
  not require permission proof.
- **Lockfile & formatting:** Keep `apps/web/tauri/Cargo.lock` synced when
  shared client crates change, and run `cargo fmt` against the Tauri workspace
  manifest, not the root workspace.

## Checks

From the repository root:

- `nix develop .#tauri-linux --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p graphql_cache_plugin` (`SQLX_OFFLINE` unset)
- Contention benchmark: see `crates/client/cache-bench/AGENTS.md` (`test/contention.rs`)

## Related

- `crates/client/README.md` · `docs/architecture/streamed-cache-sync.md` ·
  `apps/web/docs/ios-releases.md`
