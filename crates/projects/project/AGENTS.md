# initiative

Initiatives (named groupings of tasks): lifecycle, assignment policy, sharing,
properties and activity, with REST (`inbound/src/axum_router/`) and AI-tool
(`inbound/src/toolset/`) adapters. GraphQL is `crates/graphql/graphql_initiative`;
descriptions are `crates/projects/initiative_description`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p project_core -p project_inbound -p project_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- History requires current property-definition access as well as project access;
  inject the primary-backed properties port and preserve raw page cursors.
- Each initiative owns a 1:1 backing Drive folder (`"Project".initiative_id`,
  unique index `project_initiative_id_unique_idx`): create provisions it
  atomically, rename/move/share stay in lockstep, delete reparents children up
  before deleting the backing row, and legacy projects provision lazily via
  `ensure_backing_folder` / `ensureInitiativeFolder`.

- Reads check a project's tasks together through
  `InitiativeResources::view_documents`, never one task at a time.
- An update that removes members or changes sharing reads the audience before
  and after, uncached (`get_current_entity_users`, including the owner's team
  under a `TEAM` link), and names lost users on `initiative.updated`
  (`lost_access`). A failed read never fails the write.
- `inbound/src/axum_router/update.rs` refuses share changes from a scoped agent
  session (`agent_correlation::context::refuse_sharing`); member and assignee
  grants are checked where written (`entity_access_db_utils::scoped_grants`).
  A new sharing field joins the route check.
- `inbound/src/axum_router/appearance.rs` needs Edit; appearance writes use
  `activity::AppearanceUpdate` in the repository transaction and never change
  timestamps or activity ranking.
- `create_imported` is the trusted import path (ledger id, exact
  `InitialLinkShare`); replays verify initial property values and fail rather
  than overwrite edits. Initiatives are deleted permanently.
