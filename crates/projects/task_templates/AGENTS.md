# task_templates

## What it is

Task-template domain policy and primary PostgreSQL persistence for personal and team task configurations.

## Start here

- `core/src/lib.rs`: validation, current-membership authorization, and use cases.
- `outbound/src/lib.rs`: conditional writes and primary database queries.
- `crates/projects/entity_templates`: shared ownership/revision policy, calendar dates, and common field configuration.

## Scope

- Owns: task-template CRUD, task-specific validation/error mapping, and persistence.
- Not here: Teams membership and roles → `crates/accounts/teams`.

## Boundaries

- Depends on: `entity_templates` for shared policy/configuration, the 120-Unicode-character `MAX_NAME_CHARACTERS` limit, and its Teams-backed membership port.
- Used by: document_storage_service REST handlers.

## Checks

- `cargo check -p task_templates_core -p task_templates_outbound` (requires migrated local MacroDB or current SQLx metadata); this crate has no retained test files.
- After query changes: `nix develop --command just prepare_db`.

## Gotchas

- Creator attribution uses a nullable foreign key; personal ownership cascades on account deletion and team ownership survives it.
- Read Teams facts through the membership port; the template adapter never queries Teams-owned tables.
- Keep revision guards in storage and management policy in the domain service.
- Keep optional task title and `shareWithTeam` defaults inside typed JSONB configuration, separate from template identity and ownership; absent values require no migration.
- Accept a replayed creation ID only for the same creator, ownership, name, and configuration; recheck current team membership.
- Keep fixed dates as calendar labels and relative intervals bounded; template metadata never rewrites legacy absolute defaults implicitly.
