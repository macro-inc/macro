# database_syncs

## What it is

Synced tables for Databases: a table kept in sync with an outside source
(the creator's imported Granola meetings, or a Notion data source read through
their Notion connection). Rows are upserted by the source's id for
them, through the databases service, acting as the sync's creator.

## How it works

`POST /databases/{id}/syncs` (or `POST /databases/syncs` for a new database)
creates the table and its columns in one op batch under ids derived from the
client-minted sync id, then stores the sync, due at once. The harness worker
(`inbound::worker::run_worker`) leases a due sync, re-checks the creator's edit
access, reads the source, reconciles columns (`domain/columns.rs`), plans rows
(`domain/plan.rs`), then writes 500-row batches, recording each batch in
`database_sync_rows`. Granola imports mark the owner's Granola syncs due
(`inbound::call_imports::SyncOnCallImport`); otherwise Granola runs every 15
minutes and Notion every 30.

## Start here

- `src/domain/service.rs` + `src/domain/service/run.rs`: create flows and a run.
- `src/domain/plan.rs`, `src/domain/columns.rs`: the pure row and column plans.
- `src/outbound/pg_syncs_repo.rs`: leases (`due_at = 'infinity'` while leased).

## Scope

- Owns: `database_syncs`, `database_sync_rows`, the `/databases/syncs` routes
  (served by `agent_harness_service` cognition, not the document storage
  service), the worker.
- Not here: Notion reading and its column/cell mapping → `crates/import_notion`;
  Granola ingestion → `crates/granola_sync`; table writes → `crates/databases`.

## Boundaries

- Depends on: `databases` (`DatabasesService`, `DatabaseRowReads`,
  `CreatorAccess`), `import_notion` (`NotionConnections`, `macro_cells`),
  `call` (`CallImportService`), `granola_sync` (`Accounts`), `teams`.
- Used by: `services/agent_harness_service` (`cognition/server.rs` wiring and
  worker, `cognition/api.rs` routes); `packages/sdk` (`DatabaseSync`).

## Checks

- `cargo test -p database_syncs --all-features` (`SQLX_OFFLINE` unset; needs a
  migrated local MacroDB)

## Gotchas

- Rows mirror the source: a row deleted in Macro comes back next run. Only a
  complete source read deletes rows (`DrainedRows.complete`).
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
- A Notion read stops after `READ_BUDGET` and stores `read_cursor`; the next
  run resumes there. Only a read that started at the first row, reached the
  last and read every row it was given is complete, so only it deletes rows.
- Every row write and table op checks the run's lease (`holds_lease`, and the
  repository's `FOR SHARE` lock), so a deleted or taken-over sync stops its
  run at the next write.
- `POST /databases/syncs` claims its sync id in `database_sync_creates`
  before making the database, so a retry or a parallel attempt reuses that
  database; a loser removes only the database it made.
- An unreadable Notion user directory (403) leaves people cells as they are.
- A run is cut off at half its lease (`RUN_BUDGET`, the worker's backstop
  at two thirds), so no second worker takes the sync while it still writes.
  Never extend a run past `LEASE`. A run links its span to the request that
  made the sync due (`due_traceparent`).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  (span `database_sync.run`) · Skill: `database-core` · Docs:
  `docs/agent-guide/databases.md` (Synced tables)
