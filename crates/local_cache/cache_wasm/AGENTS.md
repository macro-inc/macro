# cache-wasm

The browser-only wasm-bindgen shell that exposes `cache-core`, `cache-turso` and
`turso-opfs` as the `CacheEngine` JS class to the engine worker in
`apps/web/src/lib/graphql-cache/`. Engine logic belongs in
`crates/local_cache/cache_core`; this crate owns only the wasm boundary.

## Gotchas

- Apply CRM denial through the shared authority clear, retaining queued commands; finish legacy closed markers before reads.

- Register `soup_filter_cache_adapter::task_dependency::replay` on every adopted engine; task-specific semantics stay outside cache-core.

- The engine is serialized by one async mutex (`src/shell.rs`); never add an
  entry point that bypasses it.
- Off wasm it compiles to an empty shell so workspace `cargo test` stays
  green; never make the non-wasm cfg path do real work.
- Every unrequested wipe goes through `src/shell/salvage.rs` so the mutation
  queue survives; `destroyCache` and `physicalReset` delete the copy too.
- Queued enqueue and settlement take an explicit generation and run the core's
  `_in_generation` methods under the engine lock, so stale commands settle
  without snapshots. A first account binding without a stored policy stays
  generation-neutral.
- Hydration forwards `HydrationScope` (including `contactFence`) unchanged;
  stale pages are rejected before persistence. Missing sync, SQL or reference
  support never falls back to directory enumeration or remote SQL.
- A failed WAL flush latches a physical reset.
- A sliced hydrate or query write (`prepareWrite` ... `commitWrite`) writes its
  response only at the commit, so a stop between slices leaves the cache
  without it (`src/shell/test/prepared_write.rs`).
- Mail profiles v5/v6 need the matching native engine; the server sends v5
  only after capability negotiation, and older clients get v2.
- Email send persistence belongs to the frontend email journal, never the
  cache or its mutation queue.
- Keep successful hydration and write replies when optional window-proof
  computation fails; empty proofs keep broad invalidation.
- `src/shell/channel_timeline.rs`: channel pages, commits, eviction and `onChannelsChanged`; install the listener again after a physical reset.

## Checks

- `cargo test -p cache-wasm` compiles only the empty shell. Real coverage is
  `cargo test --target wasm32-unknown-unknown -p cache-wasm` (pattern in
  `crates/local_cache/turso_opfs/README.md`).
- Schema-change cost: the ignored `schema_cost` test in
  `src/shell/test/schema_cost.rs` (release, `--include-ignored schema_cost`).
