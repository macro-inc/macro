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
- `core/src/databases.rs`: ordered body occurrences (`container_id` plus
  per-page ordinal), source ownership, and separate external dependencies
  for review; `databases/markdown.rs` skips code, comments and escaped tags.
- `core/src/macro_cells.rs`: a data source's `ColumnPlan` (column kinds,
  options, UUIDv5 ids derived from the database), its column-create ops, and
  each row's `CellWrite`s.
- `core/src/views/`: Views API models and pure saved-view translation;
  `bindings` uses the actual column plan, and `translate` returns a `NewView`
  plus typed losses that the import report must surface. Unsupported AND clauses are
  omitted; an incomplete OR group is omitted in full. Approximations preserve
  a superset of source rows and must be visibly labelled by the writer.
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

- Depends on: `connectors` (`ApiConnectionsService`; tests use its
  `FakeConnectors`), `databases_types` (the column and cell vocabulary).
- Used by: `import`, `database_syncs`.

## Checks

- `cargo test -p import_notion_core`
- `cargo test -p import_notion_outbound`

## Gotchas

- Each request is one `notion.request` span with typed fields only:
  `endpoint` (`NotionEndpoint`), `method`, `attempts`, the final `status`,
  `outcome` (`RequestOutcome`), and on failure `error_class` and
  `transport_class`. A final failure is recorded through `err`, an ERROR
  event with the content-free `Display` that marks the exported span as
  failed, and one `warn!` with those fields except `method`. The body is decoded
  inside the span: a 200 that does not decode is `not_retryable` with
  `error_class` `decode`. Never record a request's path, query, body, or Notion's response.
  `NotionError`'s `Display` and `Debug` show only its class, status and
  transport class, so `?error` stays safe. Planning stage spans
  (`notion.plan.*`) carry a typed `stage` (`PlanStage`).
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
- Errors follow Notion's documented status codes
  (developers.notion.com/reference/status-codes): `401 unauthorized` is
  `AccessLost` (token revoked or expired), `403` is `Forbidden`, and a `404`
  in Notion's error shape (`{"object":"error", ...}`) is `NotFound`. A `404`
  without that shape never came from Notion: the Pipedream proxy could not
  use the account, so it is `ConnectionUnavailable`. Both connection errors
  fail the whole plan with a "reconnect Notion" reason.
- Decoding skips (and warns on, with a parsed id and closed kind only) a
  single unreadable search/query item rather than failing the page; a query
  counts it in `RowsPage.unread`, as it does a row without `properties` or
  whose cut-off references 404 or are unreadable, so a drain that met one is
  incomplete. Lists must say `object: "list"`, and a cursor on a last page is
  an error. `query_rows` leaves cut-off references in `RowsPage.cut` for the
  caller to read with `page_references`, one request at a time. Fixtures in
  `outbound/fixtures/` cover every property type.
- The pacer decides at wake-up: a request goes an interval after the last
  one sent, past any hold. 529 backs off like 429, and every retryable status
  honours the body's `additional_data.retry_after` when the header is missing.
- Unknown property and value types map to `Unsupported` / `Empty`, never an
  error. Data sources may have a `data_source_id` parent with their containing
  `database_id` (externally synced sources); retain that database identity.
  Isolate malformed source metadata as `SourceUnavailable` rather than losing
  other sources in the same placement. Transient provider errors still propagate.
- Workspace planning uses `import::…::databases::discover`: bounded standalone
  `read_page_databases` calls, cancellation and progress, discarding markdown
  immediately. Metadata is cached per attempt; transient failures remain retryable.
  Row bodies are read only during writing. The older discovery helper is test-only.
- Database occurrences retain their original tags and byte ranges, including
  unresolved placements. Both Rust and TypeScript read the shared
  `outbound/fixtures/database_occurrences.md` grammar fixture; inline/self-closing tags
  and both quote forms count, while code, comments and escapes do not. A container returning no sources is `NeedsViews`,
  not empty: resolve linked views before declaring `EmptyContainer`. View
  selection and translation belong to the caller; a multi-source container
  retains every source, and a URL fragment never supplies the selected view.

- Select/status values retain Notion option ids as well as labels. `ColumnPlan`
  matches by id when supplied and by name only when no id was supplied; callers
  must report `option_losses` and restore reserved option mappings on resume.
  View bindings use the same stable mapping, including renamed options.
  Match view property IDs exactly before considering a single percent decode.
  Reject ambiguous alternatives before trying a unique display name. Reuse the
  resolver for timeline column planning and warning titles. Treat request IDs
  and property names carried as metadata as non-semantic.
- Formula and rollup column names use the short ` (snapshot)` suffix; the
  typed loss report explains which calculation was retained as a fixed value.
  Before planning columns, union `macro_cells::date_range_properties` from
  the source rows with stable property ids used by timeline views, then call
  `ColumnPlan::new_with_date_ranges` to preserve both date endpoints.
- `inventory::all_rows` reports raw `rows_read` separately from deduplicated
  rows, including overlap when restarting past the source result cap.
- A view listing that cannot reach its final page returns typed
  `NotionError::IncompleteViewList`; do not represent it as an upstream outage
  or cache a partial listing as complete.
- `NotionApi::list_views` returns paginated ids scoped by `ViewScope`; call
  `retrieve_view` for each full configuration. Listing by source includes
  linked views, whose `parent.database_id` may differ from the source owner.
- Table columns preserve order/width; Macro has no table column-hiding setting.
  Boards require single-select/single-person grouping; timelines require an
  imported date-range column. Unsupported settings, computed filters/sorts,
  people predicates without a complete account mapping, relative dates,
  timestamp sorts, and separate timeline end columns are
  reported as losses. Text cells are trimmed: normalize positive text literals
  and report changed literals; omit blank positive literals, text inequality and
  nonempty predicates, changed negative-contains literals, and negative option
  predicates whose source labels collapse onto one Macro option id. These losses
  broaden results and keep source rows. Mark status exclusions as approximate
  because Macro also matches empty cells. The writer owns saved-view ids and
  name uniqueness. Set ViewSetting at the translation site; diagnostic paths
  never classify settings or become display labels. Unknown settings use Other
  and a generic readable description, never a raw configuration key.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
