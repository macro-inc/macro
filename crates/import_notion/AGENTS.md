# import_notion

## What it is

Part of the Notion import. Reads a user's Notion workspace (pages, data sources
and their rows, members, page bodies as markdown) into a typed model for
`crates/import` to turn into Macro documents and databases, and maps a data
source and its saved views onto Macro database columns, cells and views.

## Start here

- `src/domain/model.rs` + `src/domain/ports.rs`: the contract (`NotionApi`,
  `NotionConnections`, `NotionError`).
- `src/domain/inventory.rs`: walking the workspace and draining rows.
- `src/domain/databases.rs`: database occurrences in page bodies.
- `src/domain/macro_cells.rs`: a data source's `ColumnPlan` and each row's
  `CellWrite`s.
- `src/domain/views/`: pure saved-view translation with typed losses.
- `src/outbound/rest.rs`: requests, retries and pacing; `src/outbound/rest/wire.rs` maps
  Notion's wire shapes.

## Scope

- Owns: reading Notion over REST (`Notion-Version: 2026-03-11`, data sources
  API) and the Notion → Macro column, cell and view mapping.
- Not here: import planning and writing Macro entities → `crates/import`; which
  connection counts and how it reaches Notion → `crates/connectors`.

## Boundaries

- Depends on: `connectors` (`ApiConnectionsService`; tests use
  `FakeConnectors`), `models_databases`.
- Used by: `import`.

## Checks

- `cargo test -p import_notion`

## Gotchas

- Read-only by construction: the client sends only a `NotionRead` (GETs plus
  the read POSTs). Never add a variant that writes to the user's Notion.
- Never record a request's path, query, body or Notion's response. Spans carry
  typed fields only; `NotionError`'s `Display`/`Debug` show only class, status
  and transport class, so `?error` stays safe.
- One `RequestPacer` per user's connection (about 3 requests/second), shared by
  every client; a `Retry-After` holds them all, so every extra request counts.
- `query_data_source` cursors are this crate's own: past Notion's 10,000-row cap
  the query restarts from the last row's `created_time`. Drain with
  `inventory::all_rows`, which de-duplicates and reports `complete: false` when
  it cannot progress, so a caller never treats missing rows as deleted.
- A `404` without Notion's error shape came from the connection proxy:
  `ConnectionUnavailable`, not `NotFound`. Connection errors fail the plan with a
  reconnect reason.
- Skip and warn on a single unreadable item instead of failing the page; count it
  in `RowsPage.unread` so the drain is incomplete. Unknown property types map to
  `Unsupported` / `Empty`.
- A container with no sources is `NeedsViews`, not empty. Rust and TypeScript
  share the `fixtures/database_occurrences.md` grammar fixture.
- Select and status options keep Notion option ids; `ColumnPlan` matches by id
  when one exists. Callers report `option_losses`.
- A view listing that cannot reach its last page is
  `NotionError::IncompleteViewList`; never cache it as complete.
- View translation omits what Macro can't express and reports it as a loss;
  approximations must keep a superset of the source rows and be labelled.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
- Docs: `crates/import/AGENTS.md`
