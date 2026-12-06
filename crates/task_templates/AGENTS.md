# task_templates

Task-template policy and primary PostgreSQL persistence for personal and team
task configurations, served by document_storage_service. Shared ownership,
revision, date and field policy (and the 120-character `MAX_NAME_CHARACTERS`
limit) come from `crates/entity_templates`.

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
- Normalise legacy content when the domain service reads it (agents once sat
  in the Assignees default); never rewrite stored JSON for it.
- Fixed dates stay calendar labels and relative intervals stay bounded;
  template metadata never rewrites legacy absolute defaults.

## Checks

- `cargo test -p task_templates` (migrated local MacroDB or current SQLx
  metadata); `src/domain/test.rs` covers reads with a fake repository. After
  query changes, `nix develop --command just prepare_db`.
