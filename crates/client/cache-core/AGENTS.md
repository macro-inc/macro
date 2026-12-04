# cache-core

## What it is

Part of the web client's shared infrastructure: the normalized GraphQL
cache engine — pure, native-tested core shared by every storage backend and
host (web, Tauri). Design doc:
`apps/web/docs/graphql-normalized-cache-plan.md`.

## How it works

GraphQL responses are normalized into keyed records (`normalize.rs`);
watched queries and the optimistic mutation queue read/write those records
through the predicate/projection IR; results are denormalized back into
GraphQL response shape for callers. A concrete `Storage` impl (e.g.
`cache-turso`) persists the records.

## Start here

- `src/engine.rs`: the `CacheEngine` — the crate's entry point, owns queued
  mutations, watched queries, and optimistic resolution. `with_response_records` composes application sidecars from already-normalized updates into the response transaction. `normalize_network` normalizes a response before its write (schema and parsed documents only, no storage) so a host derives its projections from the same records; `write_normalized_query` / `hydrate_normalized_query(_in_scope)` take that result instead of normalizing again, and hydration never installs its dependencies.
- `src/engine/window_observation.rs`: bounded immutable predicate-window proofs, one per live view (a read replaces its view's last observation; release drops it),
  over the complete change journal, selected dependencies and catalog input fields;
  unknown evidence never suppresses invalidation.
- `src/normalize.rs` / `src/denormalize.rs`: GraphQL response ↔ normalized record
  transforms.
- `src/store.rs`: the `Storage` trait every backend (e.g. `cache-turso`) implements.
- `src/schema_change.rs`: sorts opening a cache under another GraphQL schema into Compatible, Types or Reset, and builds the schema to store (the incoming one plus removed definitions kept records may hold). `schema_change/inputs.rs` holds `ProjectionInputs`, the fields projections read, and the derived list of fields storage's own rows read; a new store of derived rows adds its fields there. `schema_change/unrecorded.schema` is the schema caches stored before storage 13 were written under; it never changes after it ships ([schema changes](../README.md#schema-changes)).
- `src/engine/pass_reads.rs`: reads for a write's projection passes, each stored key once, kept for the write; the write uses them only if `Storage::write_position` has not moved, and otherwise rereads everything it takes from storage in one batch.
- `src/engine/authority.rs`: an opaque durable policy and one response generation, compared under the owner lock without read admission. Cache the authority alongside the identity in the single-owner engine and invalidate both on reset. Let the application decide whether a transition needs retirement; initial non-denials preserve offline snapshots. Carry an unfinished policy across account-witness binding and keep the closed marker until required application retirement completes; retire projection-only sources and persist rebuilt layers without changing commands or unrelated projection shadows. Generate Rust/TypeScript transport schemas with `bun run gen-cache-authority-schema --rust` from `apps/web`.
- `src/engine/retirement.rs`: selective record/optimistic cleanup that preserves authored commands, fresh query revalidations, and canonical identity metadata; recompute affected projection shadows from every surviving layer in the same storage transaction.
- `src/predicate.rs` + `src/record_selection.rs`: the predicate/projection IR
  used to select which cached records satisfy a query.
- `src/search.rs`: disposable Quick Access projection (version 6); email matches subjects and all embedded senders, never snippets or bodies; task projects (`GraphqlSoupInitiative`) index their display name with recency from `metadata`.
- `src/people.rs`, `src/engine/people.rs`: scoped local context snapshots and specialized streamed person search. Context-only stubs never establish membership; exclusions and one-to-one DM deduplication precede the bounded heap. Browser/native hosts expose the API, and the frontend leader publishes bounded context batches. Ranked cursors bind account/generation, policy/layout, context epoch and live contact/context admission tokens. Continuations may be short when prior DM aliases are skipped; only a null cursor proves exhaustion. Quick Access and migrated recipient pickers consume these windows. The ranker precomputes the viewer namespace once and compares canonical key bytes using a stack buffer; preserve exact casing, typename and foreign-viewer rejection. Policy version 6 ranks people with a positive interaction time (the frontend takes it from direct-message channels, including group and never-written DMs) above everyone else among matches at a word start, then exact-name/word-prefix tiers within each group, then contains-only matches, then an address tier for a query whose every term occurs in the address but matches no name tier; recent-first identity-tied ordering within a tier. Policy 7 adds `listPriority` (ordered groups of opaque `GraphqlContact.lists` keys) and `onlyListed`: with a list order the messaged split is superseded and people rank by name stage, then the first group holding any of their lists, then recency, with people in no group last (or dropped by `onlyListed`). Policy 8 lets the group decide before exact over word-prefix: among names starting with the query, the group, then exact before word-prefix, then recency; contains-only and address matches still follow every word-start match, each by group (`tier_order` in `name_search/reader.rs`; storage scans, skips and continuations go through it). Email-prefix and identity queries never mix with name stages and keep one tier ordered by group. Without a list order, policy 6 order is unchanged. Exact name covers the full name and, for a one-term query, the first space-separated name of a name without a comma, as the browser menus rank people. A property self pin applies only to empty browsing; automated recipient mailboxes are excluded unless explicitly addressed. Its version, and `PEOPLE_MIN_POLICY_VERSION` (5, the oldest the frontend accepts from native desktop, iOS and Android binaries released before it), are generated into the frontend contract.
- `src/people/name_search.rs`: name-first query classification and stable recent-first BLOB keys, with bounded name-word derivation in `name_search/projection.rs`, which also indexes one fact per list key plus list-scoped default/user/command rank keys (`contact_lists` is the one reading of a contact's keys for both the index and the ranker; it drops malformed or oversized keys but never truncates). Exact addresses/identities never match display-name aliases; overflow and malformed context remain explicit. Sparse rank overrides carry their publication epoch and never establish membership. `name_search/reader.rs` owns the bounded recent-first collector and scoped continuations; `Engine::search_people` is the active core entry point. It rechecks membership/flags, deduplicates current winners and uses bounded DM-alias evidence for prior pages. `PeopleReadVersion` binds the live contact admission and context tokens, including same-epoch patches without making unrelated cache writes stale a page. Browser/native hosts advertise policy 8, and the frontend sends `listPriority`/`onlyListed` only to hosts advertising 7 or later (older hosts reject unknown fields; 7 ranks name stage before group); consumers retain personal window order instead of rescoring it. Reference evidence has its own unchanged policy-4 floor.
- `src/people/sql.rs`: account/generation-fenced local SQL, with no server or directory-fold fallback. Its disposable predicate profile is derived only from viewer-scoped contacts; context stubs and foreign-viewer keys cannot establish membership. Storage returns bounded final rows, explicit incomplete/oversized results, or unsupported. A result still requires the caller's complete backfill checkpoint before being treated as directory-wide evidence.
- `src/people/references.rs`: complete cached-directory label matching with at most two witnesses per requested label. Exact/preferred-full-name/any-name modes preserve caller ambiguity rules; malformed matching records cannot establish uniqueness. `resolve_people_references` is scoped/read-only and needs ready context only when excluding secondary inboxes. The browser/native reference transport is used by migrated planners. Foreign-viewer keys are discarded before private-name matching and cannot affect completeness flags. A completed cache scan is not proof of authoritative server membership.
- `src/search/ranking.rs`: incremental top-K ranking over borrowed storage rows and optimistic shadows; copy only winners and never retain a full text-search bucket. Unicode normalization and subsequence matching live in the WASM-safe `subsequence_match` crate shared with server contact search.
- `src/engine/hydration.rs`: admission checks expected/response identity and durable generation without rebinding accounts or recreating cleared metadata. Contact writes also require a pre-fetch `contactFence`; accepted fenced responses (even identical values) consume it. Unfenced network/optimistic contact writes reject. Call under the same engine lock as persistence.
- `src/engine/staged_hydrate.rs`: a query hydrate computed while it only reads (`stage_hydrate`: the merge, projection changes and records to write) and written in a short step after (`commit_staged_hydrate`). It stages nothing when the hydrate would bind or switch the account, compose with optimistic layers, or fail admission; it holds only while `staged_hydrate_current` (revision, optimistic layers, contact fence, identity) and the host's storage check both pass. `persist_updates` is `plan_persist` then `apply_persist` for the same reason.
- `src/engine/people/sync.rs`: capture the single-owner engine's contact write fence, optionally scan at most 500 raw contact records by key, and reconcile complete exact-ID evidence. Never delete from scan omissions; reject stale fences, foreign/duplicate evidence and omitted self. Removal clears durable/hot records and invalidates dependent reads; context-only stubs are not membership. Engine replacement, clear and contact invalidation/deletion invalidate admission.
- `src/page_retention.rs`: shared Soup/database/contact snapshot budget; hydration drops viewer page/lookup wrappers, not normalized descendants. Every network write drops the viewer's channel reads (`CHANNEL_READS`): the timeline index answers them. Public profiles do not prove contact membership; only `GraphqlContact` projects into `person`.
- `src/channel_timeline.rs`, `src/engine/channel_timeline.rs`: the local channel timeline index, copied from the calendar range index. Message and activity records project to rows ordered by the server `sortKey` in a channel or thread scope; coverage spans (inclusive, with `TIMELINE_START`/`TIMELINE_HEAD` sentinels) say which stretches were fully fetched; a page is answered only inside the stretch holding its anchor, and an empty page at a stretch edge is a miss. Hidden rows (deleted replies, deleted roots without live replies) stay indexed so reset and eviction still find their records. An eviction pass takes whole channels and stops at `MAX_EVICTED_ENTRIES`, since it holds the engine.
- `src/channel_timeline/sequence.rs`, `src/channel_timeline/commit.rs`, `src/engine/channel_write.rs`: what a write may store of a channel. Normalization stamps every message and activity with the nearest enclosing response object's `seq` field (a floor: the answer is at least that new), `admits` compares the stamp with the row, the tombstone or the channel's watermark, and what is refused is dropped whole. A row exists only for a stamped record, so an answer without a `seq` never adds to a list or overwrites dated content. A `ChannelTimelineCommit` travels with the response that proves it (`NetworkWrite::channel`, or alone through `channel_timeline_commit`) and is stored in the records' transaction: coverage, watermark, removed ids as tombstones, or a reset. Every selection stamped by a `seq` must use the same message fragment, or a partial one dates fields it did not bring.
- `src/engine/pending_sends.rs`: a queued send whose message arrived (its answer was lost) leaves the server's copy shown, and a reply also its root's, once that is at least as new as the arrival. The send's mutation uuid is its message's id. Arrived means a timeline row or a tombstone, so a copy without a sequence changes nothing. Later mutations still show over it: they predict only the fields they change, and naming an entry (a reply in a root's preview) changes nothing of it, but leaves it out of their lists while the device cannot show it. Applied whenever the layers are rebuilt from the queue; a channel is not evicted while a send shows as its copy, since eviction rebuilds nothing.
- `src/engine/channel_changes.rs`: the channels a transaction changed (`changed`, `reset`, `evicted`), reported to one listener after it commits: network writes, commits, evictions, and the enqueue, settlement and rollback of an optimistic write.
- `src/queue.rs`: the optimistic mutation queue.
- `src/sync.rs` + `src/sync/run.rs` + `src/engine/sync.rs`: streamed sync runs
  (`Engine::sync_begin` builds the request from the pass, every lane's saved
  state, the calendar coverage, the app's lane documents
  (`SyncStartArgs::queries`) and `client`; the server plans the lanes and
  declares each on a `lane` line (`LaneDeclaration`), and a lane's pages are
  written with the document the request sent for its operation), the NDJSON
  frame decoder, and `Engine::sync_apply_next` (host-neutral; hosts open the
  stream and supply `SyncHooks`, in practice the adapter's `SoupSyncHooks`).
  `SyncRun` keeps one `LaneRun` per lane and the run's `RunBasis`;
  `engine/sync/page_write.rs` writes pages, `membership.rs` completes
  listings, `fence.rs` holds edited records. `SyncFailureKind` is the one
  mapping from a failure to what hosts report. A lane's `resume` checkpoint is the
  server's, stored and sent back unread. `SYNC_PROTOCOL` is the version every
  request carries; line types the engine does not know are skipped
  (`SyncFrame::Unrecognized`), anything else new needs a new version (see
  `docs/architecture/streamed-cache-sync.md`).
- `tests/`: the primary spec for engine behavior — one file per concern
  (optimistic updates, calendar range, search, subscriptions, fuzz). `tests/channel_model.rs` runs
  generated sequences of answers, pushes, deletes, sends, reloads, resets and
  evictions against a reference server (`tests/support/channel_{server,device,model}.rs`,
  also run on disk by cache-turso); raise `PROPTEST_CASES` after changing what a
  channel write admits.

## Scope

- Owns: normalization, denormalization, optimistic mutation resolution, watched
  queries, and the storage-agnostic predicate/projection IR.
- Not here: a concrete storage backend → `crates/client/cache-turso`; the wasm
  host shell → `crates/client/cache-wasm`; Soup-specific projection policy →
  `soup_filter_cache_adapter`, `soup_filter_projection`.

## Boundaries

- Depends on: `cache-schema` (schema metadata, as `meta`), `apollo-parser`
  (GraphQL parsing), `predicate-index`,
  `maybe_send`, and the WASM-safe `database_sql` compiler.
- Used by: `cache-turso`, `cache-wasm`.

## Recipes

- Add a new mutation's optimistic resolver: `src/engine.rs` (resolver registration)
  → a new `tests/<name>_optimistic.rs` first (see the existing `*_optimistic.rs` tests).
- Change what a query can select: `src/predicate.rs` → `src/record_selection.rs`
  → `src/query_inspection.rs`.

Live views retain at most 256 validated specifications; visible readers beyond
the bound rebuild a full view on every read, so keep it above what open panes register. A registration token
identifies one retained specification, not the caller's reusable view id.
`resume_live_query` hydrates durable optimistic state before token lookup;
the engine owner serializes token lookup and the read. Replacement, release,
eviction and reset make it miss. A miss requires full registration and never reuses another specification.

A specification can name a row shape (`LiveQuerySpec.row`). The view then
retains, diffs and sends the shaped row: shaping runs before the diff, so a
patch names a row field. The shape is part of the specification, so a request
with another shape (or none) is a new specification and the view resets.

## Checks

- Person transport models derive their schemas in `src/people/schema.rs`; the Rust test detects source drift. From `apps/web`, run `bun run gen-cache-people-schema --rust` after changing a model (or `--check --rust` to verify). The `schema` feature is generation-only, not required at runtime.

- `cargo test -p cache-core` (`SQLX_OFFLINE` unset).

## Gotchas

- Preserve the authority generation when binding the first account without a stored policy; commit account/authority metadata atomically on binding or reset and publish the cached authority without post-commit I/O. Reject malformed stored authority instead of treating it as absent.
- Use the shared `_in_generation` enqueue/commit methods in every host; discard stale copied data, links, and projections while retaining authored commands and fresh query revalidation descriptors. `None` is reserved for legacy native clients.

- Keep ordinary title/channel query tokens split on whitespace and commas, with each token matching independently in any order; storage filtering must remain a superset of core ranking.

- Email send persistence and cancellation belong to the frontend email journal, not the normalized cache or its mutation queue.

- Sync pages write through `Engine::sync_write_page`
  (`src/engine/sync/page_write.rs`), not `hydrate_query`: records, projections
  and lane state in one `SyncStorage::write_sync_page` transaction, without
  field changes, viewer fields, dependency fan-out or new hot-tier entries. It
  falls back to the general write for pending optimistic layers and for a
  page holding a channel entry (`is_channel_entry`), whose sequence only the
  general write's admission compares with what is held; keep its
  merge semantics in step with `write_network` / `persist_updates`
  (`soup_filter_cache_adapter`'s `a_synced_page_writes_what_hydrating_it_writes`
  compares them).
- A page the cache cannot write (GraphQL errors, no `data.user.id` or paging
  fields, an item without an id, a document or data that does not normalize)
  refuses its lane,
  not the run; storage and projection failures still fail the run.
- Sync pages leave alone the records a confirmed edit wrote (`SyncFence` in
  `src/engine/sync/fence.rs`): settled optimistic mutations, mutation
  responses, `invalidate_keys` and `fence_sync_records` (a REST edit), until a
  run that began after the edit completes. Only the run in progress and one
  begun within `CARRY_MS` (60 s, well under the server's 10-minute catch-up
  overlap) are held. A new write path for server-confirmed edits fences its
  keys too, or a page read before the edit writes the old state back. Nothing
  is fenced before the first run.
- A sync run applies frames only under its `RunBasis` (reset epoch and
  authority generation); renew `Engine::reset_epoch` on every path that wipes
  or rebinds the cache (`clear`, `external_reset`, which the account-reset
  branch of hydration calls) or retires records (a retiring authority
  transition, which a run begun before any authority would otherwise adopt). A sync page never switches the account: one for
  another account than the bound one supersedes the run. A frame is a bounded
  amount of work, not one write.
- A retiring authority transition forgets every lane's state with its marker
  (`SyncStorage::put_batch_forgetting_sync`), and deleting records drops their
  members, so retired or deleted records come back whole.
- A complete membership listing declared with `refetch` that names a key no
  scope lane holds clears the scope lanes' `watermark`, `completedAt`,
  `resume` and `passStartedAt` once every scope lane has completed, so the next run fetches them whole
  (catch-up passes never return unchanged records newly shared with the
  viewer). A key whose `metadata.createdAt` is at or after every scope lane's
  watermark (the latest) does not count: it was created after each of those
  passes started and arrives with each lane's next catch-up. Without `refetch` (every scope is
  listed whole every run) it only deletes unlisted members.
- Opaque JSON scalars must preserve floating-point values on reparse — `serde_json`
  is pulled in with the `float_roundtrip` feature; don't drop it.
- `StoredMutation.created_at_ms` is the first-enqueue time hosts report as
  `enqueuedAtMs`: a row replacing an unsent row for the same UUID inherits the
  earlier time. Lease and backoff checks take `now_ms` separately; never read
  `created_at_ms` as the current time.
- Patches structural query changes in place instead of resending full results
  (#7825); a new query shape change needs a patch path, not just a resend.
- Nix builds compile this crate from filtered sources that keep only Rust and
  Cargo files plus listed inputs. A new non-`.rs` file the library embeds
  (`include_bytes!`, `include_str!`) goes in the desktop app's `extraFileset`
  in `nix/tauri-desktop.nix` and must match `assetFilter` in
  `nix/cloud-storage.nix`, or the release AppImage build fails.

## Related

- Docs: `apps/web/docs/graphql-normalized-cache-plan.md`
