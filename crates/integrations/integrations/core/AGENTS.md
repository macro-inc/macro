# integrations_core

The domain: models, the source contract, the connection rules, the services and the tool request/response types. No I/O: sources come in as a `SourceSet` of the `source::Source` trait, the live MCP session and toolset through the `McpRuntime` port. Family guide: [`integrations`](../AGENTS.md).

## Map

- `catalog_admin`: The catalog tables' one write path (`CatalogAdmin`, over the registered `SourceSet`): refuses a serving row its source does not list, a change that hands an integration a serving row without an endpoint the one it had provided, two serving rows of one integration, nested `part_of`, and a row part of another serving while its parent does not; moves are one change. Tables: `integration_catalog/src/store.rs`; never hand-edit them (`docs/runbooks/connector-catalog.md`).
- `discovery`: Browsing the catalog (`ConnectorCatalogService`): one entry per integration, display data from its source's `apps()`.
- `mcp_runtime`: `RmcpRuntime` and the services as composed (`Connectors`, ...), which consumers name.
- `models`: The public types: ids, `Connector`, handles, errors.
- `ports`: The MCP runtime, `SourceRefusal`, `GrantState`, and the catalog tables' store and writer.
- `resolve`: The rules over a user's held connections: which one counts for each app, and what it may be used for.
- `served`: Who served a call (`ServedBy`, `Served`), who made it (`Actor`), and the one record per call (`ServedCall`) an `AuditSink` takes.
- `service`: The service traits, and `Connectors`, their one implementation over a `SourceSet`.
- `serving`: The `sources`, `integration_sources` and `integration_apps` tables (`CatalogTable`): serving rows, `part_of`, apps' names, notices; `fixture` (tests and feature `test-fakes`) builds tables row by row.
- `source`: The source contract: `SourceId`, `SourceInfo`, the seven-method `Source`, the capabilities (`Holders`, `AddressUnconnected`, `ServerDirectory`), `SourceSet`.
- `tools`: The connector tools' request and response types, which agents and Code Mode exchange.

## Gotchas

- Nothing here names or matches on a source, tests included (they use
  `alpha`/`beta`/`gamma`/`servers`). What differs between sources is data
  (`SourceInfo`, the rows, `SourceApp`), a capability the source registered,
  or a `SourceRefusal`.
- The catalog is one table for every user: an integration has at most one
  serving row, and a held connection counts only through its own source's
  row for one of its source apps. A connection with no row is drift (logged,
  not counted), never a fallback.
- A source answers nothing without a `ServedBy` (`served.rs`): a new source
  fills it with its own opaque connection id, never an email, URL or secret.
  One `AuditSink` records each call once: the service (API), the toolset
  (tool calls) and the egress proxy. Querying it:
  `docs/runbooks/connector-catalog.md`.

## Checks

- `just rust-test -p integrations_core`
