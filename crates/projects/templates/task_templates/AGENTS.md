# task_templates

Task-template policy and primary PostgreSQL persistence for personal and team
task configurations, served by document_storage_service. Shared ownership,
revision, date and field policy (and the 120-character `MAX_NAME_CHARACTERS`
limit) come from `crates/projects/templates/entity_templates`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Read Teams facts through the membership port; the adapter never queries
  Teams-owned tables.
- Creator attribution is a nullable foreign key: personal ownership cascades
  on account deletion, team ownership survives it.
- Keep revision guards in storage and management policy in the domain.
- Optional task title and `shareWithTeam` defaults live in typed JSONB
  configuration, apart from identity and ownership; absent values need no
  migration.
- Accept a replayed creation id only for the same creator, ownership, name
  and configuration, and recheck current team membership.
- Fixed dates stay calendar labels and relative intervals stay bounded;
  template metadata never rewrites legacy absolute defaults.

## Checks

- No retained tests: `cargo check -p task_templates_core -p task_templates_outbound` (migrated local MacroDB
  or current SQLx metadata); after query changes,
  `nix develop --command just rust prepare-db`.
