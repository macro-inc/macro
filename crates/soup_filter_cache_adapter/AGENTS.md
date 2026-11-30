# soup_filter_cache_adapter

## What it is

Part of the Soup query feature (Home/Recent/Signal) — the client-side piece
that lets the app filter Soup locally without a server round-trip. A
Soup-specific host adapter for the generic `predicate-index` cache: owns the
application GraphQL schema and Soup projection policy, compiling GraphQL
Soup-filter queries down to the generic query/projection IR the cache crates
understand. Runs both natively (Tauri) and compiled to wasm (web).

## Start here

- `src/lib.rs`: the GraphQL `Document`/`Selection` → `ValidatedIndexQuery`
  compile path (`compile_soup_flat_v4`) and crate-level docs.
- `src/live_query.rs`: reactive query registration/re-evaluation.
- `src/permissions.rs`: what a CRM permission change does to the cache, shared by native and browser owners. A proven denial or the loss/change of the prior team scope clears the cache as an account change does (`Engine::transition_authority` with `clear`), keeping queued mutations with their overlays retired and their legacy draft attachment recovery (`preserve_legacy_draft`); first allowed/team-less proofs and same-team regrants keep everything. There is no per-type classification: do not add one. `crm.access.owner.transition` records whether the proof was a denial, changed the generation and cleared. The ignored measurement times a denial over 100k contacts with 100k to 400k properties and pending commands (release: `cargo test --release -p soup-filter-cache-adapter --lib measure_full_permission_retirement -- --ignored --nocapture`).
- Return a resumed retirement's transition to the host so every client can discard the old generation, including when recovery was triggered by an ordinary cache read: an earlier build's closed marker is finished with the same clear.
- `src/host_projections.rs`: composition both cache hosts share: the
  account-reuse rule (`reuses_stored_identity`), server-deletion projections,
  and `SoupSyncHooks<C: SyncClock>`, the streamed sync's hooks in both hosts
  (a page composes like hydration through `write_passes`). A sync page never
  switches the account, so the sync path needs no host step before a switch
  (the browser's `salvage::forget`).
- `src/direct_patch.rs`, `src/notifications.rs`: optimistic local mutation
  and notification projection updates applied without a server round-trip.
- `src/channels.rs`, `src/database_rows.rs`, `src/mail.rs`, `src/properties.rs`:
  per-entity-kind projection/patch logic.
- `src/mail/reconciliation.rs`: invalidate contradicted Mail facts during an
  authoritative `Soup` first-page write. Use the supported view/filter and
  microsecond timestamp/key boundary; never infer thread deletion. Skip
  backfills, partial/cursor pages and identity switches. Skip a row with queued
  writes unless its authoritative facts and those facts after each prefix of
  the queue all still match the page: a queued mark read does not keep a
  thread the page left out, but an archive whose Undo is queued keeps its row.
  At most 500 local matches are checked per write; later full snapshots
  restore completeness.
- `src/projection_inputs.rs`: every stored field the projections read, by type (each kind module's `INPUTS`), which both hosts pass to `TursoStorage::adopt_schema`, so removing a field changes only the record types whose documents read it (`cache_core::schema_change`). The `a_field_no_input_names_never_changes_*` tests fail when a projection reads a field its list leaves out.
- `src/mail/retention.rs`: retain same-query server rows while local facts are
  incomplete, reject proven nonmembers, and preserve the indexed cursor.

## Scope

- Owns: translating GraphQL Soup filter queries into the generic cache IR,
  and projecting/patching cached entities for each kind.
- Not here: the generic predicate-index cache engine itself → `cache-core`,
  `item_filter_index`, `predicate_index`; the wire-format encoding of a
  projected entity → `soup_filter_projection`.

## Boundaries

- Depends on: `cache-core`, `item_filter_index`, `predicate_index`,
  `graphql_soup_filter_input`, `soup_filter_projection` (no-default-features).
  Tests also use `soup_sync_stream` (native only) to check its lane queries
  against `backfill_requirements`.
- Used by: `apps/web/tauri/graphql_cache_plugin` (native) and
  `crates/client/cache-wasm` (wasm, web).

## Recipes

- Add a filterable/projectable field: `item_filter_index`/`predicate_index`
  (if the vocabulary is new) → `soup_filter_projection` (wire encoding) →
  the matching `src/<kind>.rs` here (projection + optimistic patch), and the
  field in that kind's `INPUTS` (`src/projection_inputs.rs`).

## Checks

- `cargo test -p soup-filter-cache-adapter` (`SQLX_OFFLINE` unset).
- `CACHE_SCHEMA_DB=<storage-12 or 13 bench database> cargo test --release -p soup-filter-cache-adapter --lib schema_change_cost_on_a_retained_cache -- --ignored --nocapture`: time each schema change tier, with CPU and run-queue wait, against a physical reset, on copies of the database (`CACHE_SCHEMA_CASE` filters cases, `CACHE_SCHEMA_RUNS` sets runs, `CACHE_SCHEMA_OUT` keeps the storage-13 copy for the browser test in `cache-wasm`).

## Gotchas

- Mail pages reconcile server membership through the generic predicate engine;
  retain unknown projections with their supplied sort values, exclude confirmed
  nonmembers, and keep continuation cursors on the original indexed window.
  Reconcile only baseline rows outside that window; known live flags may reject
  incomplete rows through predicate simplification, never establish new membership.
  Exclude explicitly invalidated (`Dirty`) baseline rows in the queried scope
  unless an optimistic shadow takes precedence; an older reader must not undo
  authoritative first-page repair. Missing facts still retain server membership.

- A thread may have Drafts/Sent previews with no All Mail preview (junk);
  keep those projections complete and let each tab apply its own membership.

- Get an operation's parsed form from `parsed_document`, never
  `Document::parse`: one cache write passes the same text through the
  projection, notification, mail and property passes, and parsing a 20 KB Soup
  operation for each cost more than the write.
- Hosts pass one `WriteResponse` to the notification, Mail and property passes
  (`*_for`, `*_for_response`, `augment_authoritative_response`) so a write
  normalizes its response once; normalizing a Soup page costs milliseconds.
  Build it with `WriteResponse::with_updates` from the engine's
  `Engine::normalize_network` and write with `write_normalized_query`, so the
  passes and the write share that one normalization.
- Hosts run those passes through `write_passes` (or `WritePasses::step` to
  yield between them), never one by one: it reads each stored key once
  through `Engine::pass_reads` and keeps what it read for the write that
  follows, which reuses it only while `Storage::write_position` holds still.

- What a page must hold (`backfill_requirements`) is chosen by operation
  name, and the streamed sync's server names its lane operations: change a
  name or a rule only together with `soup_sync_stream::LANE_QUERIES`, keeping
  names native apps already shipped rely on.
- This crate must stay wasm-compatible — no `sqlx`, no native-only crates in
  default features; native-only test fixtures live under
  `[target.'cfg(not(target_arch = "wasm32"))'.dev-dependencies]`.
- Native apps run this crate from their binary while the web bundle updates
  over the air, so web code meets older versions. Requests use
  `deny_unknown_fields`: send a new field only once a result shows the engine
  supports it, as `endCursor` does for a Mail page's `through`.

## Related

- Rules: `.agents/rules/web/data.md`
