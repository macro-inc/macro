# databases_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`databases`](../AGENTS.md).

## Map

- `axum_router`: Axum router for the databases endpoints: typed reads and batched ops, the one write surface of a database's sc…
- `starter_router`: Authenticated starter provisioning endpoint.
- `toolset`: Agent tools over the same `DatabasesService` port and receipts as the HTTP routes, so a tool reaches exactly…

## Scope

- Owns HTTP routers, AI tools, and transport-local database/query errors.
- Preserve typed receipts, refusal bodies, status codes, and trace fields;
  storage and entity policy remain in core services.

## Checks

- `just rust-test -p databases_inbound --all-features`
