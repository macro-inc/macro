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

- Depends on: `databases` (`DatabasesService`, `DatabasesProjectService`, `DatabaseRowReads`,
  `CreatorAccess`), `import_notion` (`NotionConnections`, `macro_cells`),
  `call` (`CallImportService`), `granola_sync` (`Accounts`), `teams`.
- Used by: `services/agent_harness_service` (`cognition/server.rs` wiring and
  worker, `cognition/api.rs` routes); `packages/sdk` (`DatabaseSync`).

## Checks

- `cargo test -p database_syncs --all-features` (`SQLX_OFFLINE` unset; needs a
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
- A Notion read checks `READ_BUDGET` before every request (query page or
  one row's cut-off references), and a stop stores `read_cursor` as the page
  cursor plus the rows of that page already read; a failed run keeps it. A
  scan can span runs: rows are stamped with `scan_generation`
  (`database_sync_rows.seen_generation`), and only the run ending a clean scan
  deletes, the rows no part of it read. A cursor Notion refuses starts a new
  scan.
- Table writes run inside `while_holding`: a transaction holding the sync
  row `FOR KEY SHARE` (lease id and expiry) until the write commits (at most
  90 s), so a delete waits and a takeover skips, while marking the sync due
  does not wait. It uses two pooled connections per write. Row-ledger writes
  and `finish` check the lease the same way.
- `POST /databases/syncs` claims its sync id in `database_sync_creates`,
  then makes the database under an id derived from the sync id
  (`create_database_with_id`), so retries, parallel attempts and the worker
  (which finishes creates whose request stopped) converge on one database;
  nothing is deleted.
- People Notion's directory does not place (guests, no email, or a 403) leave
  their cells as they are, per row; the directory is read only when a column
  names people. `source_revision` keeps an older read from overwriting a
  newer row.
- A run is cut off at half its lease (`RUN_BUDGET`, the worker's backstop
  at two thirds), so no second worker takes the sync while it still writes.
  Never extend a run past `LEASE`. A run links its span to the request that
  made the sync due (`due_traceparent`).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
  (span `database_sync.run`) · Skill: `database-core` · Docs:
  `docs/agent-guide/databases.md` (Synced tables)
