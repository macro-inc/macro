# cache-core

The web client's normalized GraphQL cache engine: a pure, natively tested core shared by
every storage backend and host (web, Tauri, mobile). `src/engine.rs` (`CacheEngine`) is
the entry point; `tests/` is the spec, one file per concern. Storage →
`crates/client/cache-turso`; wasm host → `crates/client/cache-wasm`; Soup projection
policy → `crates/local_cache/soup_filter_cache_adapter`.

## Recipes

- New optimistic resolver: write `tests/<name>_optimistic.rs` first, then register it in
  `src/engine.rs`.
- Change what a query can select: `src/predicate.rs` → `src/record_selection.rs` →
  `src/query_inspection.rs`.
- Changed a person transport model (`src/people/schema.rs`): from `apps/web`,
  `bun run gen-cache-people-schema --rust`; authority models use
  `gen-cache-authority-schema --rust`.

## Checks

- `cargo test -p cache-core`; changed cache queries get the `cache-query-review` skill.

## Gotchas

- Keep optional version-3 task recipes for old hosts; clear them on overlay retirement without dropping queued commands. Only registered replay adapters repair missing-parent patches; generic patches stay strict. Keep task semantics in the Soup adapter.
- `src/schema_change/unrecorded.schema` never changes once shipped; a new store of derived
  rows adds its fields to `src/schema_change/inputs.rs`
  ([schema changes](../../clients/AGENTS.md#schema-changes)).
- Sync pages write through `Engine::sync_write_page`, not `hydrate_query`; keep its merge
  in step with `write_network`/`persist_updates`
  (`a_synced_page_writes_what_hydrating_it_writes` compares them).
- A new write path for server-confirmed edits must fence its keys
  (`src/engine/sync/fence.rs`), or an older sync page writes the old state back.
- Renew `Engine::reset_epoch` on every path that wipes, rebinds or retires records; a sync
  run applies frames only under its basis.
- `SYNC_PROTOCOL`: unknown line types are skipped; anything else new needs a new version
  ([streamed sync](../../../docs/architecture/streamed-cache-sync.md),
  [runbook](../../../docs/runbooks/streamed-cache-sync.md)).
- Hosts advertise a people policy version; send new request fields only to hosts
  advertising it, since older ones reject unknown fields.
- Context-only stubs and public profiles never establish contact membership, and contact
  sync never deletes from scan omissions. Storage filtering must stay a superset of core
  ranking.
- Keep `serde_json`'s `float_roundtrip` feature: opaque JSON must reparse floats.
- `StoredMutation.created_at_ms` is the first-enqueue time, never "now".
- Nix builds see only Rust and Cargo files: a new embedded non-Rust file goes in
  `extraFileset` in `nix/tauri-desktop.nix` and `assetFilter` in `nix/cloud-storage.nix`,
  or the release build fails.
- Channel timeline (`src/channel_timeline*`, `src/engine/channel_*`, `pending_sends.rs`): per-record `seq` admission, coverage and tombstones; a sync page holding a channel entry takes the general write. See [channel timeline cache](../../../docs/architecture/channel-timeline-cache.md); after changing admission, raise `PROPTEST_CASES` for `tests/channel_model.rs`.

Plan: [normalized cache](../../../apps/web/docs/graphql-normalized-cache-plan.md).
