# foreign_entity

## What it is

Shared infrastructure used across many product features (GitHub PRs, Soup,
documents, memory, AI tools): generic CRUD storage for records sourced from a
third-party system, following the hexagonal architecture pattern.

## Start here

- `core/src/models.rs`: `ForeignEntity`, `SourceId`, and the create/patch
  shapes.
- `core/src/ports.rs` + `core/src/service.rs`: the service and its
  listing/query port.
- `outbound/src/pg_foreign_entity_repo.rs`: the Postgres adapter.

## Scope

- Owns: the generic foreign-entity row (source id, owning entity, payload)
  and its listing/filter query.
- Not here: what a specific foreign entity's payload means (e.g. pull request
  fields) → `crates/integrations/github_pull_requests`, which stores its typed columns on
  top of this crate's rows.

## Boundaries

- The facade preserves model-only, `ports`, `service`, `outbound`, `inbound`,
  and default activation. Core imports the owning entity-access core directly;
  filter AST types stay pure there. Native filter traits remain on the facade
  `ports` edge and in outbound, and HTTP error mapping stays in inbound.

- Core depends on: `entity_access_core` (ports), `item_filters` (AST only),
  and `pagination_types`.
- Used by: `github_pull_requests`, `github`, `soup`, `documents`, `memory`,
  `agent_tools`, `document_storage_service`, `document_cognition_service`,
  `authentication_service`, `mcp_service`.

## Recipes

- Add a new foreign entity source: the owning domain crate stores its typed
  columns through `core/src/ports.rs` → `outbound/src/pg_foreign_entity_repo.rs`
  (shared query/listing logic lives here, not per-source).

## Checks

- `cargo test -p foreign_entity_core --all-features` for lookup policy.
- `cargo test -p foreign_entity_inbound --all-features` for HTTP contracts.
- `cargo test -p foreign_entity_outbound --all-features` with `SQLX_OFFLINE`
  unset against a verified, dedicated MacroDB instance.
- `cargo test -p foreign_entity --all-features` for the facade.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
