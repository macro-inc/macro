# soup_filter_cache_adapter

## What it is

The client side of Soup (Home, Recent, Signal, Mail, CRM lists): the Soup host
adapter for the generic cache. It owns the app's GraphQL schema and Soup
projection policy, compiles Soup filter queries to the cache's IR, and projects
and patches each entity kind. Runs natively (Tauri) and as wasm (web).

## Start here

- `src/lib.rs`: the Soup query → `ValidatedIndexQuery` compile path.
- `src/write_passes.rs`: the notification, Mail and property passes of a write.
- `src/host_projections.rs`: what both hosts share, including sync hooks.
- `src/projection_inputs.rs`: every stored field each kind's projection reads.
- `src/mail.rs`, `src/crm.rs`, `src/channels.rs`, `src/agent_sessions.rs`:
  per-kind projection and optimistic patches.
- `src/permissions.rs`: CRM snapshot retirement on lost access.

## Scope

- Owns: Soup query compilation and per-kind projection and patching.
- Not here: the cache engine → `crates/client/cache-core`; the index →
  `crates/item_filter_index`, `crates/predicate_index`; wire encoding →
  `crates/soup_filter_projection`; sync lanes → `crates/soup_sync_stream`.

## Boundaries

- Depends on: `cache-core`, `item_filter_index`, `predicate_index`,
  `graphql_soup_filter_input`, `soup_filter_projection`.
- Used by: `apps/web/tauri/graphql_cache_plugin` (native) and
  `crates/client/cache-wasm` (web).

## Recipes

- Add a filterable field: `crates/item_filter_index` / `crates/predicate_index`
  (new vocabulary) → `crates/soup_filter_projection` → `src/<kind>.rs` → the
  kind's `INPUTS` in `src/projection_inputs.rs`.

## Checks

- `cargo test -p soup-filter-cache-adapter` (`SQLX_OFFLINE` unset).
- Schema change cost: `CACHE_SCHEMA_DB=<bench database> cargo test --release -p
  soup-filter-cache-adapter --lib schema_change_cost_on_a_retained_cache --
  --ignored --nocapture`.

## Gotchas

- Stay wasm-compatible: no `sqlx` or native-only crates in default features;
  native-only test fixtures go under the non-wasm `dev-dependencies` target.
- Native apps run this crate from their binary while the web bundle updates
  over the air. Requests use `deny_unknown_fields`, so send a new field only
  once a result shows the engine supports it.
- A projection that reads a field must list it in its kind's `INPUTS`
  (`a_field_no_input_names_never_changes_*` tests catch misses).
- Get parsed operations from `parsed_document`, never `Document::parse`, and run
  passes through `write_passes` with one `WriteResponse`: re-parsing or
  re-normalizing a Soup page per pass costs more than the write.
- `backfill_requirements` is keyed by operation name; change a name or rule only
  with `soup_sync_stream`'s `LANE_QUERIES`, keeping names shipped apps use.
- Mail reconciliation never infers thread deletion or new membership from
  incomplete facts, and answers a query awaiting a storage backfill as
  unsupported. Keep attachment kinds in step with
  `crates/client/cache-turso/src/storage/mail_attachments.rs`.
- Shared fixtures pin Rust to the web: `src/channel_list_row.rs` must match
  `apps/web/src/lib/queries/soup/graphql/channel-list-row.ts` (corpus
  `src/channel_list_row/corpus.json`, `UPDATE_CHANNEL_LIST_ROW_CORPUS=1` on its
  vitest suite), and `fixtures/` feeds both sides' tests; change them together.
- Only a channel push's unfiltered notification edge establishes status
  membership.

## Related

- Rules: `.agents/rules/web/data.md`
- Docs: [client crates](../client/README.md),
  `crates/client/cache-core/AGENTS.md`
