# entity_access_management

## What it is

Shared infrastructure backing entity access, mainly for the Projects
feature: manages `entity_access` row updates triggered by entity lifecycle
events — adding/removing an entity from a project, and moving a project.

## Start here

- `core/src/ports.rs`: `EntityAccessManagementRepository` (add/remove from
  project, move project) and `EntityAccessManagementService`.
- `core/src/service.rs`: the service implementation.
- `outbound/src/pg_repo.rs`: the Postgres adapter (feature `outbound`,
  default-on).

## Scope

- Owns: propagating project-membership changes into `entity_access` rows.
- Acquire the shared transaction guard before reading project sources or
  descendants, so propagation cannot recreate a concurrently revoked grant.
- `move_project` calls `project_grants::refuse_filing` before it removes the
  old grants, so a scoped agent session can't move a folder, or its contents,
  under one whose grants would reach someone new.
- Not here: checking access levels → `crates/entities/entity_access`; the raw insert/
  delete helpers it calls → `crates/entities/entity_access_db_utils`.

## Boundaries

- The facade preserves `domain`/`outbound` paths and default `outbound` +
  `ports` activation. Domain callers use `entity_access_management_core`
  with `ports`; the `db` feature of the shared source type belongs only to
  `entity_access_management_outbound`.

- Depends on: `entity_kind`, `entity_access_management_types`,
  `permissions_types`, `entity_access_db_utils` (feature `outbound`).
- Used by: `crates/email/email`, `crates/projects/folder`, `crates/comms/ai_chat`, `crates/documents/documents`,
  `crates/macro_db/macro_db_client`, `services/document_storage_service`,
  `services/email_service`.

## Recipes

- Add a lifecycle event: `core/src/ports.rs` (repository method) →
  `core/src/service.rs` → `outbound/src/pg_repo.rs` → a fixture under
  `outbound/fixtures/*.sql`.

## Checks

- `cargo test -p entity_access_management_core` for the domain.
- `cargo test -p entity_access_management_outbound` (`SQLX_OFFLINE` unset;
  requires a verified, dedicated MacroDB instance).
- `cargo test -p entity_access_management` for the facade.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
