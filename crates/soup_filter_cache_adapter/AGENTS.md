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
- `src/channel_list_row.rs`: the `channel-list` live-view row shape (`LiveQueryRequest.row`), the fields the Chat sidebar shows in the web entity's names. It must match `apps/web/src/lib/queries/soup/graphql/channel-list-row.ts`: both are checked against `src/channel_list_row/corpus.json`, which `UPDATE_CHANNEL_LIST_ROW_CORPUS=1` on that vitest suite regenerates. Change the two together.
- `src/permissions.rs`: CRM snapshot retirement shared by native and browser owners. Retire on proven denial or loss/change of the prior team scope; first allowed/team-less proofs and same-team regrants preserve snapshots, while account changes use the engine reset. Trace retirement phases and scanned/retired counts. Derive property-owner sidecars from already-normalized responses through `response_property_owners` and commit them in the response transaction; skip traversal when no properties are selected. Track property ownership from each field's own arguments; keep independently owned properties and received notification history. Retire copied optimism and persist rebased link updates without deleting authored commands, fresh query revalidations, identity bindings, unrelated projection shadows, or legacy draft attachment recovery. Classify optimism before removing retired CRM owner sidecars, and retain independent owner associations. The ignored full-retirement measurement covers large normalized/projection/property sets with pending commands.
- Return a resumed retirement's transition to the host so every client can discard the old generation, including when recovery was triggered by an ordinary cache read.
- `src/host_projections.rs`: composition both cache hosts share: the
  account-reuse rule (`reuses_stored_identity`), server-deletion projections,
  and `SoupSyncHooks<C: SyncClock>`, the streamed sync's hooks in both hosts
  (a page composes like hydration through `write_passes`). A sync page never
  switches the account, so the sync path needs no host step before a switch
  (the browser's `salvage::forget`).
- `src/direct_patch.rs`, `src/notifications.rs`: optimistic local mutation
  and notification projection updates applied without a server round-trip.
- `src/task_dependency.rs`: task-specific reciprocal/blocked-state replay registered through cache-core's generic hook in both hosts. Apply authored add/remove IDs to the preceding effective graph, preserve teammate links and private-prerequisite conservatism, and treat Completed/Canceled as closed. Keep legacy full-set recipe decoding for durable compatibility.
- `src/crm.rs`: CRM companies and contacts. A selection carrying every
  `COMPANY_INPUTS`/`CONTACT_INPUTS` field replaces the document, any other
  patches the facts it carries, and one that changes `VIEWED_UPDATED` without
  the field that decides it leaves the record dirty. Optimism only patches, so
  a create enters a list from its authoritative mutation result. CRM documents
  carry no property or notification facts. `first_page_updates` marks dirty
  the cached records a CRM-only first page (`Soup` or Quick Access's
  `SoupPreviewPage`) left out of its range, as Mail does, except contacts
  sorted after a listed one with their email.
- `src/agent_sessions.rs`: agent sessions, as CRM records: a selection with
  every `INPUTS` field (`ownerFollows` among them) replaces the document, any
  other patches the facts it carries, so a session never seen with
  `ownerFollows` stays incomplete and lists keep its server row. No fact is
  viewer-relative: a record's arrival is its access. Optimism
  only patches. `first_page_updates` marks dirty the cached sessions a first
  `Soup` page with a session leg left out of its range (any kind of row bounds
  the range).
- `src/channels.rs`, `src/database_rows.rs`, `src/mail.rs`, `src/properties.rs`:
  per-entity-kind projection/patch logic.
- `src/calls.rs`: index complete viewer-relative snapshots from responses and
  pushes. An older record without a projection retains its server baseline
  evidence. Call-only first pages repair their bounded contradicted window.
  Call lists stay unmaintained until recovery covers missed status and access
  changes. Call sort timestamps do not advance on viewer attendance changes.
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

- Mail attachment kinds come from the thread's `attachments` refs and each
  attachment record's `mimeType`, read from the response or else from storage;
  `attachments` is a projection input, not a Mail profile field. A response that
  does not select `attachments` keeps the stored kinds. Keep the rule in step with
  cache-turso's backfill (`storage/mail_attachments.rs`). While storage still
  writes a fact into documents it stored before it had it
  (`PredicateIndexStorage::backfilling`), a query reading it is answered from the
  server: `mail::page` answers a query that `awaits_backfill` as unsupported,
  and the write passes of its first page write the facts first
  (`write_passes::write_awaited_facts`), since reconciliation reads the page as
  evidence of what every document in its window holds. Reconciliation refuses
  a page that reaches it while they are missing. After the batches, storage
  may still doubt shadows composed before them
  (`PredicateIndexStorage::doubted_shadows`), which the index leaves out of
  every query reading the fact: `mail::page` answers such a query as
  unsupported while any is left, and reconciliation adds the ones a page left
  out to the threads it checks. Every prefix of their replay applies the
  queued writes as the server does, a write under a local key reaching the
  thread its settled create named (the alias records, as the engine loads its
  queue); its end, or the whole queue as stored composed as a push composes
  it (without the aliases), must match the shadow but for the doubted facts.
  Each prefix is composed as storage composes a shadow
  (`compose_effective_optimistic_prefixes`), so a write past the attribute
  limit that a later one undoes does not end the replay.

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

- A property's owner comes from the response whenever an entity in it lists
  the property (`properties`): a parent's snapshot carries it, and an entity
  outside `PARENTS` (an initiative, an agent session) has no index document.
  Only a property written without its entity looks its owner up in the index
  (`owners`), which can walk every profile's sort index up to the window cap:
  never run that lookup for a property the response already places.

- What a page must hold (`backfill_requirements`) is chosen by operation
  name, and the streamed sync's server names its lane operations: change a
  name or a rule only together with `soup_sync_stream::LANE_QUERIES`, keeping
  names native apps already shipped rely on.
- This crate must stay wasm-compatible — no `sqlx`, no native-only crates in
  default features; native-only test fixtures live under
  `[target.'cfg(not(target_arch = "wasm32"))'.dev-dependencies]`.
- `fixtures/web-shared-threads-email-filter.json` is what the web's
  `sharedThreadsFilters` (Quick Access's share check) sends for 1, 7 and 37
  ids, one case to a line, and the range of a full page of 499 ids. Its web
  test and `src/mail/test/shared_threads.rs` both read it, so a builder change
  on either side fails until the file and the other side follow. The full page
  is too large to keep as data: both sides build it from the range and check
  its shape (balanced, each id once, within `MAX_FILTER_DEPTH`), and the Rust
  test also reads it through the engine. The cases' ids and the range are kept
  by hand; rewrite the cases' filters with `UPDATE_SHARED_THREADS_FIXTURE=1 bun
  run test -- shared-mail-backfill` from `apps/web`, which a run with `CI` set
  ignores.
- `fixtures/web-viewer-inboxes.json` holds the web's `MailAccounts` document
  and the `GraphqlUser` record selection Quick Access reads the viewer's
  inboxes with before the links read answers. `src/mail/test/viewer_inboxes.rs`
  writes the one and reads with the other through the real engine, and a web
  test in `apps/web/src/lib/queries/email/quick-access.test.ts` keeps both
  equal to the generated documents; edit it by hand.
- Native apps run this crate from their binary while the web bundle updates
  over the air, so web code meets older versions. Requests use
  `deny_unknown_fields`: send a new field only once a result shows the engine
  supports it, as `endCursor` does for a Mail page's `through`.

- A channel push can include both the full active notification edge and bounded
  display edges. Only the unfiltered edge establishes indexed status membership.

## Related

- Rules: `.agents/rules/web/data.md`
