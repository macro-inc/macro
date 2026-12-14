# entity_access_management

Propagates entity lifecycle events into `entity_access` rows: adding or removing
an entity from a project, and moving a project. Access checks live in
`crates/entities/access/entity_access`; the raw insert and delete helpers in
`crates/entities/access/entity_access_db_utils`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p entity_access_management_core -p entity_access_management_outbound` (local MacroDB from
  `just setup_macrodb`).

## Gotchas

- Acquire the shared transaction guard before reading project sources or
  descendants, so propagation cannot recreate a concurrently revoked grant.
- `move_project` calls `project_grants::refuse_filing` before it removes the
  old grants, so a scoped agent session can't move a folder, or its contents,
  under one whose grants would reach someone new.
- A new lifecycle event gets a fixture under `fixtures/*.sql`.
