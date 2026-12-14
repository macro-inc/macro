# foreign_entity_inbound

The inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core. Family guide: [`foreign_entity`](../AGENTS.md).

## Map

- `axum_router`: Axum router for foreign entity endpoints.

## Scope

- Owns routes, identity extraction, and `ForeignEntityApiError` HTTP mapping.
- Preserve wildcard external IDs and indistinguishable inaccessible/missing
  lookup responses; core owns visibility decisions.

## Checks

- `just rust-test -p foreign_entity_inbound --all-features`
