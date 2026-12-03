# database_syncs

## What it is

Synced tables for Databases: a table kept in sync with an outside source
(the creator's imported Granola meetings, or a Notion data source read through
their Notion connection). Rows are upserted by the source's id for
them, through the databases service, acting as the sync's creator.

## How it works

`POST /databases/{id}/syncs` (a client syncing into a new database creates it
first through the databases API)
creates the table and its columns in one op batch under ids derived from the
client-minted sync id, then stores the sync, due at once. The harness worker
(`inbound::worker::run_worker`) leases a due sync, re-checks the creator's edit
access, reads the source, reconciles columns (`core/src/columns.rs`), plans rows
(`core/src/plan.rs`), then writes 500-row batches, recording each batch in
`database_sync_rows`. Granola imports mark the owner's Granola syncs due
(`inbound::call_imports::SyncOnCallImport`); otherwise Granola runs every 15
minutes and Notion every 30.

## Start here

- `core/src/service.rs` + `core/src/service/run.rs`: create flows and a run.
- `core/src/plan.rs`, `core/src/columns.rs`: the pure row and column plans.
- `outbound/src/pg_syncs_repo.rs`: leases (`due_at = 'infinity'` while leased).

## Scope

- Owns: `database_syncs`, `database_sync_rows`, the `/databases/syncs` routes
  (served by `agent_harness_service` cognition, not the document storage
  service), the worker.
- Not here: Notion reading and its column/cell mapping → `crates/integrations/import_notion`;
  Granola ingestion → `crates/integrations/granola_sync`; table writes → `crates/databases/databases`.

## Boundaries

- Depends on: `databases` (`DatabasesService`, `DatabasesSyncWrites`, `DatabaseRowReads`,
  `CreatorAccess`), `import_notion` (`NotionConnections`, `macro_cells`),
  `call` (`CallImportService`), `granola_sync` (`Accounts`), `teams`.
- Used by: `services/agent_harness_service` (`cognition/server.rs` wiring and
  worker, `cognition/api.rs` routes); `packages/sdk` (`DatabaseSync`).

## Checks

- `cargo test -p database_syncs -p database_syncs_core -p database_syncs_inbound -p database_syncs_outbound --all-features` (`SQLX_OFFLINE` unset; needs a
  migrated local MacroDB)

## Gotchas

- Rows mirror the source: a row deleted in Macro comes back next run. Only a
  complete, clean scan deletes rows (see below).
- A column someone deletes or retypes, or whose Notion property changes type,
  is detached for good: its cells stay and the field is never added back.
- Ids are derived (UUIDv5) from the sync id, so a retried create or a run cut
  short finds the table, columns and options it made; insert row ids are
  reserved before the insert and reused on the next run.
- A row the databases service refuses is marked `refused_at` in
  `database_sync_rows` and retried after every other write, at most
  `RETRIES_PER_RUN` per run, least recently refused first; a batch stops
  after `REFUSALS_PER_BATCH` refusals and leaves its untried rows for the next
  run. The run then finishes `Partial { skipped_rows, read_complete }`.
- A Notion read is cut off at `READ_BUDGET` (every request is bounded by it),
  and a stop stores `read_cursor` as the page cursor plus the rows of that
  page already read; a failed run keeps it. A row's cut-off references get
  `ROW_BUDGET`; a row past it is unread for that scan (cells kept, no
  deletes), as is a row whose references keep failing (5xx, transport). A
  failed query page or a rate limit after rows were read keeps them.
- `skippedRows` is counted from the ledger at finish (rows refused,
  reserved and never written, or deferred past a batch's refusal budget
  (`deferred_at`), in any part of the scan), not from the last run. A row
  the source holds as written is settled (`settle_rows`: refusal and
  deferral cleared, revision forward) even with nothing to write.
- Database errors reach logs, traces and responses by class only
  (`database_error_class`, 409 for refusals): a refusal can quote a source's
  values or titles. A synced table's create picks its name again when
  another table takes it meanwhile. A
  scan can span runs: rows are stamped with `scan_generation`
  (`database_sync_rows.seen_generation`), and only the run ending a clean scan
  deletes, the rows no part of it read. A cursor Notion refuses starts a new
  scan.
- A run's table writes go through `DatabasesSyncWrites::apply_sync_ops` with
  a `SyncWriteFence::Lease`: inside the databases service's own transaction,
  `database_sync_fenced_write` (a SQL function in this crate's migration)
  checks the lease (id and expiry) holding the sync row `FOR KEY SHARE` and
  records the written rows in `database_sync_rows`, revisions only moving
  forward. A delete waits, a takeover skips, cancellation rolls back. The
  creator's edit access is resolved again before every write. Row-ledger
  writes outside a table write (`reserve_rows`, `park_rows`, `forget_rows`,
  `mark_seen`, `settle_rows`, `defer_rows`) and `finish` check the lease the same way.
- A deleted sync's id, or a stopped claim's, goes to
  `database_sync_tombstones`, so a create of it still in flight cannot store
  it again; `claim_source`, `finish_claim`, `delete_sync` and the table
  delete trigger take the id's advisory lock (level 5 of the lock order)
  before they read or write its rows, so the tombstone check never reads a
  stale snapshot.
- A database keeps one live sync per source: a Notion data source by its
  canonical id (`NotionId` normalizes case and dashes), Granola per creator
  (it is their meetings). `create_sync` answers the live sync of the source
  under any id. Otherwise it stores a claim in `database_sync_claims` under
  its id before any table is made (`claim_source`), makes the table, then
  stores the sync and ends the claim in one transaction (`finish_claim`).
  The table's id derives from the sync id, so a create that finds another's
  claim finishes it under that id: a create cut off between the table and
  the sync leaves its claim and table to the next create, never a second
  table. A Notion claim finished by another editor stores that editor as
  creator. Both steps are short transactions under a transaction-scoped
  advisory lock on the database and source key, with `lock_timeout` bounding
  every wait (`CLAIM_LOCK_WAIT`): a wait past it is `SlotBusy`, a 429 with
  `Retry-After`. No connection is held across the table write. The table
  write is fenced on the claim (`apply_claimed`, a `SyncWriteFence::Claim`
  running `database_sync_claim_fenced_write`, which holds the claim
  `FOR SHARE`): a claim stopped (`delete_sync` by the proposed id ends it and
  tombstones the id) or finished and since removed writes nothing, and the
  create answers `ClaimEnded`. Deleting a synced or claimed table retires
  its sync id in the delete's transaction (`database_sync_table_deleted`, a
  `BEFORE DELETE` trigger on `database_tables` from the claims migration): the
  claim ends and the id is tombstoned, since the table's history keeps its
  id from being made again; the source's next create claims a fresh id.
  Every path follows the lock order below. A
  recovered table publishes mappings only for
  the columns it has; fields the source gained meanwhile get columns on the
  first run. `finish_claim` answers the slot's live sync, and drops the
  claim, when another writer stored one. `IdTaken` means the id is live
  anywhere, deleted, or another slot's claim, checked under the id's lock
  before any table is made. No unique index on `database_syncs` backs the rule yet (it
  would 500 the old writer during a rollout or rollback; a follow-up adds it
  once this code is everywhere).
- `claim_due` starts a scan (new `scan_generation`) whenever the sync has no
  `read_cursor`, so an interrupted scan never shares a generation.
- People Notion's directory does not place (guests, no email, or a 403) leave
  their cells as they are, per row; the directory is read only when a column
  names people. `source_revision` keeps an older read from overwriting a
  newer row.
- A run is cut off at half its lease (`RUN_BUDGET`, the worker's backstop
  at two thirds), so no second worker takes the sync while it still writes.
  Never extend a run past `LEASE`. A run links its span to the request that
  made the sync due (`due_traceparent`).

## Lock order

One hierarchy for everything that touches a synced table's sync; a path
takes a prefix-ordered subset, never a lower level and then a higher one.
The full per-path table is the module doc of
`src/outbound/pg_syncs_repo/claims.rs`; change both together.

0. the acting user's `"User"` row, 1. `database_entities` row,
2. `databases` row, 3. `database_tables` row
(its version), 4. the slot's advisory lock, 5. the sync id's advisory lock
(`lock_sync_id`), 6. `database_syncs` / `database_sync_claims` row,
7. tombstone and row ledger.

- Fenced writes (a run's lease, a create's claim) check the fence after the
  batch's table locks, inside `PgCellStore`.
- A finish answers an already promoted claim with two plain reads and no
  lock; only a finish that may insert takes 0, 1, 3, 4, 5, 6 (it reads the
  tombstone without locking it).
- Fenced writes take the writer's `"User"` row before the database.
- A profile delete holds 0 exclusively first, a permanent database delete 1;
  each cascade below runs in Postgres' order, safe because every other
  holder of a lower level holds that one first. Claims reach a profile
  delete only through their database (`owner` has no foreign key).
- The order covers the locks our paths take. Cascades of unrelated deletes
  can still cross; profile, table and permanent database deletes retry a
  deadlock victim through `pg_conflict_retry`.
- A deadlock victim on a claim or finish is `CreateInterrupted` (409); only
  a lock wait past `CLAIM_LOCK_WAIT` is `SlotBusy` (429).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  (span `database_sync.run`) · Skill: `database-core` · Docs:
  `docs/agent-guide/databases.md` (Synced tables)
