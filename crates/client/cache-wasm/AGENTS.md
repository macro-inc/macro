# cache-wasm

## What it is

Part of the web client's shared infrastructure: the browser-only
wasm-bindgen shell exposing `cache-core` + `cache-turso` + `turso-opfs` as a
`CacheEngine` JS class to the engine worker in
`apps/web/src/lib/graphql-cache/`.

## Start here

- `src/shell.rs`: the `CacheEngine` class; translates JS calls into
  `cache-core` calls behind one async mutex. `open_cache_inner` opens OPFS
  and adopts the worker's schema before anything reads; hydrate, checkpoint
  and WAL-flush entry points live here too.
- `src/shell/sync.rs`: the streamed sync surface driven by
  `apps/web/src/lib/graphql-cache/worker/sync-driver.ts`.
- `src/shell/salvage.rs`: keeps the mutation queue across unrequested wipes.
- `src/shell/authority.rs`: durable policy transitions and generation fences.
- `src/shell/people.rs`: person context, search and local people SQL.
- `src/query_telemetry.rs`: slow-query callbacks and storage I/O totals.

## Scope

- Owns: the wasm boundary (operation-id interning, Promise signatures) and
  composing `soup-filter-cache-adapter` at the browser edge.
- Not here: engine logic → `crates/client/cache-core`; Soup projection policy
  → `soup_filter_cache_adapter`, `soup_filter_projection`; OPFS storage →
  `crates/client/cache-turso`, `crates/client/turso-opfs`.

## Boundaries

- Used by `apps/web` only, through generated glue; no Rust crate depends on
  this one.

## Recipes

- New engine capability: implement it in `cache-core` → add the
  wasm-bindgen method in `src/shell.rs` → update the TS caller in
  `apps/web/src/lib/graphql-cache/`.

## Checks

- `cargo test -p cache-wasm` compiles only the empty non-wasm shell.
- Real coverage: `cargo test --target wasm32-unknown-unknown -p cache-wasm`
  (pattern in `crates/client/turso-opfs/README.md`); browser-ABI tests live in
  `src/shell/test/` and `tests/authority.rs`.
- Schema-change cost: the ignored `schema_cost` test in
  `src/shell/test/schema_cost.rs` (release, `--include-ignored schema_cost`).

## Gotchas

- The engine is serialized by its async mutex; never add a second entry
  point that bypasses it.
- Off-wasm compiles to an empty shell so workspace `cargo test` stays green;
  never make the non-wasm cfg path do real work.
- Every unrequested wipe goes through `src/shell/salvage.rs` so the
  mutation queue survives; `destroyCache` and `physicalReset` delete the
  copy too.
- Queued enqueue and settlement take an explicit generation and run the core's
  `_in_generation` methods under the engine lock, so stale commands settle
  without snapshots. First account binding without a stored policy stays
  generation-neutral.
- Hydration forwards `HydrationScope` (including `contactFence`) unchanged;
  stale pages are rejected before persistence. Missing sync, SQL or reference
  support never falls back to directory enumeration or remote SQL.
- A failed WAL flush latches a physical reset.
- Mail profiles v5/v6 need the matching native engine; the server sends v5
  only after capability negotiation, older clients get v2.
- Email send persistence belongs to the frontend email journal, not the
  cache or its mutation queue.
- Keep successful hydration and write replies when optional window-proof
  computation fails; empty proofs keep broad invalidation.

## Related

- Docs: `docs/architecture/streamed-cache-sync.md`
- Rules: `.agents/rules/rust/architecture.md` · Tests:
  `crates/client/cache-turso/tests/web.rs` (browser parity)
