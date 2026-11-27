# entity_registry

## What it is

Shared infrastructure used across every owned-entity feature: the owning
crate for the `entity` table, recording one owner per in-scope resource,
plus the owner-grant policy for what access that owner implies.

## Start here

- `src/lib.rs`: crate-level doc comment explains the split with
  `entity_registry_db_utils` and `shared_entity_registry` — read it first.
- `core/src/service.rs` + `core/src/ports.rs`: `EntityRegistryService` /
  `EntityRegistryRepository` (reads).
- `core/src/owner_grant_policy.rs`: `OwnerGrantPolicy` — which access
  grants a given owner type implies.
- `core/src/creation_principal.rs`: resolving who gets recorded as creator
  vs. owner (bots vs. users).
- `outbound/src/pg_entity_registry_repo.rs`: the Postgres adapter (feature
  `postgres`).

## Scope

- Owns: reads of the `entity` table and the owner-grant policy.
- Not here: effective access (who can view/edit) → `crates/entities/entity_access`;
  transactional writes → `crates/entities/entity_registry_db_utils`;
  shared types (`NewEntityRecord`, `Owner`, errors) →
  `crates/entities/shared_entity_registry`.

## Boundaries

- The facade preserves root convenience exports and `domain` paths; `axum`
  and `postgres` still select their adapters, with no default features.
- Shared write helpers and owning types stay in their existing sibling crates.
  SQLx owner traits activate in adapters, never through core feature aliases.

- Depends on: `shared_entity_registry`, `entity_kind`, `model_owner`,
  `macro_authorization_core` (identity facts), `bot_id`; inbound adds
  `macro_authorization` (feature `axum`) for extraction.
- Used by: `crates/ai/memory`, `crates/ai/agent_tools`, `crates/projects/folder`,
  `crates/agents/agent_harness`, `crates/accounts/teams`, `crates/agents/agent_session`,
  `crates/comms/ai_chat`, `crates/documents/documents`, `crates/agents/bots`,
  `crates/clients/document_storage_service_client`, and most services that create
  owned entities.

## Recipes

- Add an ownable entity type: `shared_entity_registry` (`RegisteredEntityType`)
  → `core/src/owner_grant_policy.rs` (grants for the new type) →
  `entity_registry_db_utils` (callers register rows there).

## Checks

- `cargo test -p entity_registry_core --all-features` for owner/principal policy.
- `cargo test -p entity_registry_inbound --all-features` for extraction.
- `cargo test -p entity_registry_outbound --all-features` with `SQLX_OFFLINE`
  unset against a verified, dedicated MacroDB instance.
- `cargo test -p entity_registry --doc` for the facade convenience exports.

- `ExternalChat` is a registered kind; adding a chat records the human owner and direct owner grant in one transaction.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Crate:
  `crates/entities/entity_registry_db_utils`
