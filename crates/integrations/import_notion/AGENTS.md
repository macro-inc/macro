# import_notion

## What it is

Part of the Notion import feature. Reads a user's Notion workspace (pages,
data sources and their rows, members, page bodies as markdown) into a typed
model for the `import` crate to turn into Macro documents and databases, and
maps a data source onto Macro database columns and cells
(`domain::macro_cells`).

## Start here

- `core/src/model.rs` + `core/src/ports.rs`: the contract (`NotionApi`,
  `NotionConnections`, `NotionError`).
- `core/src/inventory.rs`: walking the workspace; scope, row draining,
  markdown splicing.
- `core/src/macro_cells.rs`: a data source's `ColumnPlan` (column kinds,
  options, UUIDv5 ids derived from the database), its column-create ops, and
  each row's `CellWrite`s.
- `outbound/src/rest.rs`: requests, retries, pacing; `rest/wire.rs` maps
  Notion's wire shapes to the model.
- `outbound/src/connected.rs`: reaching Notion through the user's `notion`
  connection, over the connectors `ApiConnectionsService`.

## Scope

- Owns: reading Notion over REST (`Notion-Version: 2026-03-11`, data sources
  API), and the Notion → Macro database column and cell mapping.
- Not here: import planning, writing Macro entities → `crates/integrations/import`;
  which connection counts and how it reaches Notion → `crates/integrations/connectors`.

## Boundaries

- Core owns model, ports, inventory, and column/cell mapping without connector
  transport. `databases_types` remains the existing vocabulary dependency.
- Outbound keeps normal `connectors` API re-exports and the legacy normal
  provider/default request; tests keep its `test-fakes` feature.
- A core-only consumer uses `import_notion_core` with defaults disabled; this
  source split alone does not establish a pure resolved transitive graph.
- Used by: `import`.

## Checks

- `cargo test -p import_notion_core`
- `cargo test -p import_notion_outbound`

## Gotchas

- Read-only by construction: the REST client can only send a `NotionRead`
  (GETs, plus the read POSTs `/v1/search` and `/v1/data_sources/{id}/query`);
  never add a variant that writes to the user's Notion.
- One `RequestPacer` per user's Notion connection (~3 requests/second), shared
  by every client of it; a `Retry-After` holds every request on it.
- `query_data_source` cursors are this crate's own JSON, not Notion's: past
  Notion's 10,000-row cap the query restarts from the last row's
  `created_time`, so drain with `inventory::all_rows`, which de-duplicates.
  When more rows share one `created_time` than the cap, the query cannot
  progress: the page says `RowsNext::Truncated` and `DrainedRows.complete`
  is `false`, so a caller never treats the missing rows as deleted.
- `inventory` counts rows and samples titles from the search results (rows are
  pages there) and queries a data source only when search showed none of its
  rows; the ~3 requests/second pacing makes every extra request count.
- Decoding skips (and warns on) a single unreadable search/query item rather
  than failing the page; fixtures in `outbound/fixtures/` cover every property type.
- Unknown property and value types map to `Unsupported` / `Empty`, never an
  error.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
