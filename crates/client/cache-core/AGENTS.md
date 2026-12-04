# cache-core

## What it is

The web client's normalized GraphQL cache engine: a pure, natively tested core
shared by every storage backend and host (web, Tauri, mobile). It normalizes
responses into keyed records, runs watched queries and the optimistic mutation
queue over them, streams sync pages in, and serves local people and Quick
Access search.

## Start here

- `src/engine.rs`: `CacheEngine`, the entry point (mutations, watched queries,
  optimistic resolution, hydration).
- `src/normalize.rs` / `src/denormalize.rs`: response ↔ record transforms.
- `src/store.rs`: the `Storage` trait every backend implements.
- `src/predicate.rs` + `src/record_selection.rs`: the predicate/projection IR.
- `src/sync.rs` + `src/engine/sync.rs`: streamed sync runs and frame decoding.
- `src/people.rs`: local people search, ranking policy and references.
- `tests/`: the engine's spec, one file per concern.

## Scope

- Owns: normalization, optimistic mutations, watched and live queries, the
  storage-agnostic IR, streamed sync, local search ranking.
- Not here: storage → `crates/client/cache-turso`; the wasm host →
  `crates/client/cache-wasm`; Soup projection policy →
  `crates/soup_filter_cache_adapter`; email send journal → the web frontend.

## Boundaries

- Depends on: `cache-schema`, `apollo-parser`, `predicate-index`, `maybe_send`,
  `database_sql`, `subsequence_match`.
- Used by: `cache-turso`, `cache-wasm`.

## Recipes

- New optimistic resolver: write `tests/<name>_optimistic.rs` first, then
  register it in `src/engine.rs`.
- Change what a query can select: `src/predicate.rs` →
  `src/record_selection.rs` → `src/query_inspection.rs`.
- Changed a person transport model (`src/people/schema.rs`): from `apps/web`,
  `bun run gen-cache-people-schema --rust`; authority models use
  `gen-cache-authority-schema --rust`.

## Checks

- `cargo test -p cache-core` (`SQLX_OFFLINE` unset).
- Changed cache queries: the `cache-query-review` skill.

## Gotchas

- `src/schema_change/unrecorded.schema` never changes once shipped; a new store
  of derived rows adds its fields to `src/schema_change/inputs.rs`
  ([schema changes](../README.md#schema-changes)).
- Sync pages write through `Engine::sync_write_page`, not `hydrate_query`; keep
  its merge in step with `write_network`/`persist_updates`
  (`a_synced_page_writes_what_hydrating_it_writes` compares them).
- A new write path for server-confirmed edits must fence its keys
  (`src/engine/sync/fence.rs`), or an older sync page writes the old state back.
- Renew `Engine::reset_epoch` on every path that wipes, rebinds or retires
  records; a sync run applies frames only under its basis.
- `SYNC_PROTOCOL`: unknown line types are skipped; anything else new needs a new
  version ([streamed sync](../../../docs/architecture/streamed-cache-sync.md)).
- Hosts advertise a people policy version; send new request fields only to hosts
  advertising it, since older ones reject unknown fields.
- Context-only stubs and public profiles never establish contact membership, and
  contact sync never deletes from scan omissions.
- Storage filtering must stay a superset of core ranking.
- Keep `serde_json`'s `float_roundtrip` feature: opaque JSON must reparse floats.
- `StoredMutation.created_at_ms` is the first-enqueue time, never "now".
- Nix builds see only Rust and Cargo files: a new embedded non-Rust file goes in
  `extraFileset` in `nix/tauri-desktop.nix` and `assetFilter` in
  `nix/cloud-storage.nix`, or the release build fails.

## Related

- Docs: [cache plan](../../../apps/web/docs/graphql-normalized-cache-plan.md),
  [client crates](../README.md),
  [streamed sync runbook](../../../docs/runbooks/streamed-cache-sync.md)
