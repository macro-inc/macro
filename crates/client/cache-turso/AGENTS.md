# cache-turso

## What it is

Part of the web client's shared infrastructure: the production Turso
(SQLite-compatible, embedded) storage adapter for `cache-core`'s normalized
GraphQL cache — native for tests/Tauri, OPFS-backed on wasm32.

## Start here

- `src/storage.rs`: `TursoStorage` — implements `cache_core::store::Storage`
  with the frozen compound-key schema and strict-head mutation leasing. Retiring
  optimistic layers atomically replaces affected projection shadows with the core
  composition of surviving layers; preserve unrelated shadows and command metadata.
- `src/driver.rs`: Turso connection/transaction handling, including checked row-at-a-time query visitation. Every checkpoint changes the WAL's state and Turso then drops the page cache at the next read. On native connections Turso checkpoints inside the COMMIT that takes the WAL 1,000 frames past the last checkpoint, keeps restarting the log at the next write and checkpoints on close; a host with an idle point (the native plugin's `engine/idle.rs`) calls `TursoStorage::checkpoint_if_due` there, which runs the same passive copy from 500 frames. The browser's connection has Turso's automatic actions off (`Db::owns_checkpoints`): the idle call copies from 4,000 frames, a COMMIT reaching 10,000 copies right after, and a healthy close empties the log, each a passive copy followed by a restart checkpoint with nothing left to copy. Never let a restart or truncate checkpoint copy frames: Turso starts the log over in it before the database file is synced (`src/storage/test/wal_checkpoint.rs` fails the WAL and database syncs inside the copy). Once a passive copy is complete the WAL stays due until the next write, so the call skips it: Turso's explicit checkpoint drops the page cache even with nothing to copy.
- `src/storage/contact_search.rs` / `.sql`: validate the partial `records_contacts_cover_idx` on `records(__typename, id, value)` and explicitly select it after the bound text prefilter. The pinned planner otherwise chooses the extra table lookup. Decode one row at a time for before-limit policy; never add a final SQL limit or collect the corpus. Ordinary search retains its existing covering-only path.
- `src/storage/people_sql.rs`: local relational reads over contact facts in the existing predicate index, not another database or Rust catalog. Derive facts in record transactions, delete them with records, and rebuild in bounded batches only when the profile/account stamp changes. Generic caller projections cannot override these cache-owned facts. SQL reads only needed attributes and limits final results before decoding; enforce both row and byte budgets. Pin fact joins to document/attribute primary-key seeks: the unhinted Turso plan can choose quadratic attribute scans at 100k. The owned profile's layout version 3 also derives bounded name words, epoch-scoped ranking facts, and per-list membership and list-scoped rank facts. Delta updates change only differing facts; activity updates must not rewrite name-word postings. Rebuild older derived profiles in bounded batches while preserving authority, queue and generation. The indexed reader serves menu policy 8; there is no remote or old-scoring fallback.
- `src/storage/name_search.rs`: indexed name-policy reader over existing owned facts, in one read transaction. Probe at most 129 posting IDs; broad reads bound ordered work to 4096 rank keys per default/current-epoch stream, then use a complete matching stream if needed. The address stage reads the `email_lower` fact with the same LIKE terms as contains. Eligibility and current-window DM dedup precede stopping; prior DM aliases use bounded target lookups. Overflow/incomplete records remain explicit streaming paths. Missing/stale projection stamps reject, never empty success. Core and both host families use this path for policy 8. With a list order, each group walks its lists' scoped rank streams in recency order (so a group smaller than the window still stops early), then people in no group walk the plain streams excluding every requested list; `NameSearchRead::scan_start`/`can_stop_at` take the scan's group. The exact-name and word-prefix stages are still read one after the other although a list order interleaves them by group; a continuation can sit in the word-prefix stage while exact names in later groups are still ahead, so `stages()`, `scan_start` and the stop rules compare through the core's `tier_order`, never by stage alone. The exact-name seed is a range on the full-name fact from the query (inclusive) to the query followed by `!`, the byte after a space (exclusive), so it holds the full name and every `query <rest>` name and first names stay index seeks; the core recheck drops the rest. Within a stage, messaged rows (positive time) sort before unmessaged ones in rank-key order, so early stopping bounds the rest of a stage by the time in the current key. `tests/common/name_search.rs` checks native/OPFS parity with the complete bounded-memory reference.
- `src/storage/schema_store.rs`: the stored GraphQL schema (`cache_schema`) and `adopt_schema`, which applies a schema change's tier in one write transaction: a Types change drops its types' facts before their documents (explicit deletes, or keeping the other documents' facts and recreating the tables when the type holds more than half of the documents, never the per-document cascade), then their records, Quick Access rows and `DERIVED_STORES`; a Reset clears every refetchable row. Both keep identity, authority and the queue, with the identity metadata (alias, coalescing UUID, tombstone) of every record they drop, read one row at a time before the drop, and retire overlays that no longer fit, with their queued projections; shadows are composed again through the aliases settled creates left. A tier whose statement fails or that runs out of space rolls back and resets instead (`ResetReason::Failed`); a corrupt file or an uncertain write still needs a physical reset. A new table of rows derived from records goes in `DERIVED_STORES` ([schema changes](../README.md#schema-changes)).
- `src/storage/search.rs`: bucket scans over the covering browse index with a Rust byte-subsequence prefilter (not SQL LIKE, which Turso runs several times slower) and checked borrowed-row decoding; reuse the key buffer and let core copy only winners, never collect or limit text results first.
- `src/storage/queue_salvage.rs`: the mutation queue carried across a physical reset: `salvage_queue` reads it from a session that still opens, `SalvageFile` is its crash-safe file format, `import_queue` writes it into the fresh database with the stored schema it was read under (`schema_store::import`). A new table or metadata key the queue depends on belongs in `SalvagedQueue`. A queue frame of a new format keeps the older formats readable: a storage 12 database's side file holds format 1, and stale-database cleanup counts its writes.
- `src/key.rs`: the compound key schema (frozen — see Gotchas).
- `src/error.rs`: `TursoStorageError` / `PhysicalResetReason`.
- `tests/storage_conformance.rs`, `tests/shared_conformance.rs`: the shared
  conformance suite every storage backend must pass.

## Scope

- Owns: translating `cache-core`'s `Storage` trait onto a real Turso database,
  on both native (tests) and wasm32 (browser, via `turso-opfs`).
- Not here: the cache engine logic itself → `crates/client/cache-core`; the
  wasm-bindgen host shell → `crates/client/cache-wasm`.

## Boundaries

- Depends on: `cache-core`, `turso_core`, `turso-opfs` (wasm32 target only).
- Used by: `cache-wasm`.

## Recipes

- Add a storage operation: implement it in `src/storage.rs` → add a case to
  `tests/storage_conformance.rs` (native) and the `tests/web.rs` wasm suite.

## Checks

- `cargo test -p cache-turso` (`SQLX_OFFLINE` unset).
- `cargo test -p cache-turso --test people_sql`: real local counts, late matches, Unicode LIKE, DISTINCT, grouping, virtual columns, bounded output and scope refusal. The shared contract also runs over OPFS in `tests/web.rs`. `--release --test people_sql -- --ignored --nocapture` exercises 100k records plus self and persisted reopening.
- `cargo test --release -p cache-turso --test contacts -- --ignored --nocapture`: hydrate 100k normalized contacts in bounded pages, reopen, search, and materialize only winners. The regular native and OPFS contact suites also check account resets and omitted viewer wrappers.
- `cargo test -p cache-turso --test people`: context publication, stale writes, membership, exclusions, late winners, DM deduplication, ranked continuation/clock/epoch fencing, and scoped bounded reference evidence without allowing context-only membership; the same scenario runs over OPFS. `--release --test people -- --ignored --nocapture` measures 100k-row policy searches.
- `cargo test -p cache-turso --test search -- --ignored --nocapture`: explicit 100k-row search measurement.
- `cargo test -p cache-turso --test wal_checkpoint`: the idle call, the log restart after it and Turso's own checkpoint without it; `--lib wal_checkpoint` adds sync failures inside the copy, then a crash or close and a reopen, the page cache across a skipped call, and the browser's own checkpoints (4,000-frame idle copy, 10,000-frame cap, close).
- The `web` wasm test target checks streamed search over real OPFS; use the [browser runner](../turso-opfs/README.md#repeatable-verification).
- `cargo test --release -p cache-turso --lib compare_search_scan_options -- --ignored --nocapture`: isolate prepared-statement, covering-index, and borrowed-row costs on a temporary database, without changing production schema.
- `cargo test --release -p cache-turso --lib generated_chains_long_run -- --ignored`: 1,000 generated storage upgrade chains with interruptions, each checked against a fresh file at the target version.
- `CACHE_MIGRATION_DB=<bench database> cargo test --release -p cache-turso --lib upgrade_cost_on_a_retained_cache -- --ignored --nocapture`: time the 11 to 12 upgrade, and each of its statements, and the open of a storage 12 rewrite with its 12 to 13 step, against an ordinary reopen of the same database: any closed cache file of this build written under the `cache-bench` scope, such as the production-size p50 and p90 files the separate `cache-bench` generator writes. Linux only: its I/O, CPU and memory counters read `/proc`.

## Gotchas

- Opening skips the structural schema checks and statement prepares when a digest of `sqlite_schema` equals `FRESH_SCHEMA_DIGEST`. A change to `CREATE_SCHEMA`, the calendar schema, or how a new turso revision records them changes the digest: `used_database_reopens_with_the_pinned_schema_digest` fails with the new value to pin. Run the browser check with `--features browser-test-hooks --test web` (see Checks).
- Turso refuses SQL expressions nested past its parser's limits (recursion and tree height, 100 each). The sort-index window (`storage/bounded_selection.rs`) joins every partition's predicate into one expression, so it prepares through `driver::prepare_unless_refused` and takes the set-based plan when Turso's parser refuses the SQL; only the parser can say what fits, so do not estimate depth. `many_partitions_with_deep_predicates_stay_within_the_expression_limit` covers both sides of the limit. The set-based plan, which has no fallback, can still exceed it: a match-all tag filter over about 128 tags passes the request and predicate bounds, and when the window gives up on it (no match within its candidate budget) the residual compiles into one AND chain too deep for the parser. The completeness probes refuse past 100 partitions; the app's filter compilers emit at most five.
- An ID-list filter (every searched partition seeded by exact values, one of them a list) skips the sort-index window when a count of its facts through `exact_facts_lookup_idx`, capped at the window's candidate budget + 1, fits that budget (`bounded_selection::listed_within_window`): the window tests each candidate against the whole `IN` list, which Turso scans, while the set-based plan seeks the lookup index once per value from a `VALUES` table (`SqlPredicateCompiler::exact_alternatives`). Never drive a long value list with `f.value IN (...)` over `exact_facts`. When Turso refuses the set-based SQL (a residual flattened past the parser's depth) it takes the window. `storage/test/id_list_semantics.rs` runs each descriptor through both plans and checks them against `evaluate_reference`.
- Email send persistence and cancellation belong to the frontend email journal, not the normalized cache or its mutation queue.
- Permission retirement pages raw and projection-only keys through covering keys, retaining the distinction between an initial cursor and an empty ID. Whole-projection deletion skips old fact reconstruction but still rebases ordered pending contributions; preserve queue rows, retry metadata, and identity bindings.

- Storage 12 added the covering browse index and the partial contact payload index; the registered 11 to 12 step builds both in place. A pre-release local 12 shape missing the contact index still rejects as incompatible: it already says 12, so no step runs. Fresh/current shape reopen preserves records, queued writes and generation. Benchmark only with fresh synthetic profiles, not user caches.
- Derived sort rules (`item_filter_index::SORT_FACT_DERIVATIONS`) are backfilled in place on open, not by a storage step: meta `sort_fact_derivations` lists the fingerprints of the rules applied, and only the missing ones run, so adding a rule leaves the others' facts (and their stale copies) alone.
- Mail attachment kind facts are backfilled after the open, not in it (`storage/mail_attachments.rs`): the open reads where they stand (`derived_sorts::ensure_version`) and writes only the queued writes' Mail documents (`mail_attachments::open`, bounded by the queue, before an engine loads it: an engine composes shadows from the copy of the queue it loaded), and each `TursoStorage::write_attachment_facts` call, which hosts make when idle, writes one batch in its own transaction and records the next in the `mail-attachment-facts:1@…` entry of `sort_fact_derivations`, which becomes `mail-attachment-facts:1` after the last. An older build's open rewrites that list without the entry, so the next open starts over. Until then `backfilling` reports `mail-attachment`, and hosts must answer every query reading it from the server; `finish_backfill` writes every batch left, which the adapter's write passes do before reconciling a first page that reads it. Each batch: read the documents by the scope index and the thread and attachment records by key, a batch at a time; joining `records` into the document scan let the planner scan every thread record per batch (500 threads took 287 ms instead of 16). A batch drops its documents' kinds through the primary key (`+attribute` in `delete_sql`): on the lookup index the delete read every attachment fact written so far, and the batches took 10 s at 30,000 threads instead of 0.8. Attachment records are decoded 512 at a time and only their types kept; facts go in 128 to a statement, in place of an authoritative document's own when its thread record names its attachments (an older build stores new attachments without rewriting kinds). The last batch marks the kinds of every complete Mail shadow uncertain (`optimistic_uncertain_attributes`) and writes no fact: which composition wrote a shadow last is not stored, and a push (without the aliases settled creates left) and a settlement (with them) can give it different kinds, so composing it again, whole or kinds only, changed what one of them left. The thread's next composition replaces it. While a marked shadow is left the entry is `mail-attachment-facts:1@d`: no batch is left (`attachment_facts_pending` is false, so hosts stop), but `doubted_shadows` lists the marked keys, so the adapter answers kind-filtered lists from the server and decides those threads in reconciliation; the first call that finds none left stops reporting them, and the next open records the facts written. It is bounded by the queue. The open's pass gives queued writes' Mail documents their kinds (as `schema_store`'s `conform_queue` rewrites the queue for a tier): every push composes a thread's shadow from them again. Its rule is the Mail projection's; change both together. `open_cost_at_n_and_2n` (ignored, release; `MAIL_ATTACHMENT_THREADS` defaults to the bench p90 cache's 15,000 threads and twice that) and `open_cost_on_a_retained_cache` (`MAIL_ATTACHMENT_DB`) time the open and the batches.
- Projection 6 includes the visible local-part fallback in contact matching; storage schema remains 12. It is independent of the context-aware person-policy API.
- Contact verification keyset-scans `records` through the existing typename/id key, visits at most 500 rows plus one undecoded lookahead, and returns only scoped IDs and scalar progress. Deletion maintains the existing search/predicate projections transactionally; do not add a contacts table or whole-directory ID set. `tests/people_sql.rs` covers bounded verification/deletion at 1k and optionally 100k; `tests/web.rs` exercises the same contract over OPFS.
- Projection 5 adds viewer-scoped contacts and removes public-profile membership; retention version 2 shares the bounded viewer-page budget with contact search/lookup snapshots. Neither changes storage schema 12 or clears durable data.
- Quick Access projection version upgrades rebuild derived rows from retained normalized records; preserve the mutation queue and storage generation (covered by `src/storage/test/search_projection.rs`). Storage versions are separate: see the upgrade steps below and `../README.md#storage-upgrades`.
- Streamed-sync lane state and members (`src/storage/sync.rs`) describe cached
  records: every path that drops records (`reset_with_records`, format
  migration, a schema change that drops any type's records, through
  `schema_store::DERIVED_STORES`) drops them too, a retiring authority
  transition forgets them (`put_batch_forgetting_sync`), and `delete_batch*`
  drops the deleted records' member rows through `sync_members_record_key_idx`.
  Storage schema 14 adds their tables and that index: a native file upgrades
  in place (`upgrade_13_to_14`, keeping its records), and a browser build opens
  a new database, whose name embeds the version.

- `#![forbid(unsafe_code)]` and `#![deny(missing_docs)]` — this crate is held to
  a stricter bar than most because it's the single physical-disk commit point.
- The compound-key schema and payload encoding are frozen; an incompatible or
  uncertain on-disk state is classified for physical reset, never silently
  migrated, copied, or redirected to a fallback backend.
- One exception is a storage version with a registered chain of steps in
  `storage/migration.rs`, which is upgraded in place, never silently: one write
  transaction per step, which also advances `meta.storage_schema_version`, so an
  interrupted upgrade resumes. The last step's transaction runs the frozen-schema
  checks (later opens skip them on finding a fresh file's schema digest), so a
  rejected chain leaves the version before its last step. Only native files
  reach a step: browser database names embed the storage version, so a browser
  build opens a new database instead, and its open (`OlderStorage::Reset`)
  resets an older version found under its own name. Bumping
  `STORAGE_SCHEMA_VERSION` without a step fails to compile; clearing `STEPS`
  declares that older files reset. Freeze a step's SQL when registering it:
  never use the current schema constants, which a later version changes. Each
  step gets a test beside the 11 to 12 one in `test/migration.rs`. A missing
  chain, a newer version, or a failing step still resets.
- Storage 13 adds `cache_schema`; its step creates the table empty, and the first `adopt_schema` stores a schema, reading an unrecorded cache as `cache_core::schema_change::unrecorded_schema`. Dropping rows for a schema change is logical, not a physical reset: `schema_store.rs` may recreate `records` and the tables derived from it, but must put the identity and authority records back, and never touches `mutation_queue` or `meta`. A native file of another schema compatibility epoch is moved to this build's namespace with its stored schema marked unreadable (`leave_epoch`), so adoption resets it and keeps the queue; `migrate_previous_format` marks one at a previous cache format the same way, in its own transaction.
- The other exception is a cache format version listed in
  `MIGRATABLE_CACHE_FORMAT_VERSIONS`: `migrate_previous_format` drops the
  refetchable records and every table derived from them in one transaction,
  recreating the tables as a schema Reset does (`clear_records`), keeps queued mutations and optimistic layers, reads the
  identity and authority records and every record's identity metadata in the
  previous format and writes them back in this one, marks the stored schema
  unreadable so adoption resets the queued projections, and rewrites the
  namespace. Everything else still resets. The compaction swap after it moves
  the migrated file to `.backup` first; `open` moves a lone backup back, so a
  crash between the two renames keeps the queue. When that move fails, the
  open fails with `FileOperation`, never a reset, which would delete the
  backup.

## Related

- Rules: `.agents/rules/rust/architecture.md`
