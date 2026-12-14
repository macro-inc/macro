# database_webhooks_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`database_webhooks`](../AGENTS.md).

## Map

- `axum_router`: Axum router for database webhooks, mounted beside the databases router at `/databases`.

## Scope

- Owns credential extraction, program rejection, and transport-local error mapping.
- Database failures delegate to the database adapter's canonical HTTP wrapper.

## Checks

- `just rust-test -p database_webhooks_inbound --all-features`
