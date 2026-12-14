# properties_inbound

Part of the Databases and CRM features: the Properties HTTP API (feature `axum`: routes, router state, OpenAPI paths) and the AI property/tag toolset (feature `ai_tools`), both driving the `properties_core` domain service. It is its own crate so a route or tool edit rebuilds only this crate and the roots that serve it, not the ~100 crates that depend on `properties`. Family guide: [`properties`](../AGENTS.md).

## Map

- `axum_router`: Axum inbound adapter for the properties domain.
- `toolset`: Toolset inbound adapter for the Properties service.

## Start here

- `src/axum_router.rs`: router, state and error-to-status mapping;
  `axum_router/` holds one file per resource (definitions, options, tags,
  entities, managed).
- `src/toolset.rs`: `PropertiesToolContext` and `properties_toolset()`.

## Boundaries

  (axum), `ai_toolset` (agent_tools).
  `agent_tools`.

## Checks

- `just rust-test -p properties_inbound` (uses `properties_core`'s dev-only `mock` feature).

The PostgreSQL contact access and merged-id router tests live in
`properties_service` (test target `properties_access`).

## Tool contracts

- AI property/tag adapters omit legacy chat targets; this does not change
  persisted property entity types.
