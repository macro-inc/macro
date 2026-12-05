# import_notion

Reads a user's Notion workspace (pages, data sources and rows, members, page
bodies as markdown) over REST (`Notion-Version: 2026-03-11`, data sources API)
for `crates/importers/import`, and maps a data source and its saved views onto Macro
database columns, cells and views (`core/src/macro_cells.rs`,
`core/src/views/`). Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Read-only by construction: the client sends only a `NotionRead` (GETs plus
  the read POSTs). Never add a variant that writes to the user's Notion.
- Never record a request's path, query, body or Notion's response. Spans carry
  typed fields only; `NotionError`'s `Display`/`Debug` show only class, status
  and transport class, so `?error` stays safe.
- One `RequestPacer` per user's connection (about 3 requests/second), shared by
  every client; a `Retry-After` holds them all, so every extra request counts.
- `query_data_source` cursors are this crate's own: past Notion's 10,000-row
  cap the query restarts from the last row's `created_time`. Drain with
  `inventory::all_rows`, which de-duplicates and reports `complete: false` when
  it cannot progress, so a caller never treats missing rows as deleted.
- A `404` without Notion's error shape came from the connection proxy:
  `ConnectionUnavailable`, not `NotFound`. Connection errors fail the plan with
  a reconnect reason.
- Skip and warn on a single unreadable item instead of failing the page; count
  it in `RowsPage.unread` so the drain is incomplete. Unknown property types
  map to `Unsupported`/`Empty`.
- A container with no sources is `NeedsViews`, not empty. Rust and TypeScript
  share the `fixtures/database_occurrences.md` grammar fixture.
- Select and status options keep Notion option ids; `ColumnPlan` matches by id
  when one exists. Callers report `option_losses`.
- A view listing that cannot reach its last page is
  `NotionError::IncompleteViewList`; never cache it as complete.
- View translation omits what Macro can't express and reports it as a loss;
  approximations must keep a superset of the source rows and be labelled.
