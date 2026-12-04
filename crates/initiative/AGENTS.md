# initiative

## What it is

Part of tasks and project management: initiatives are named groupings of
tasks. This crate owns initiative lifecycle, assignment policy, sharing,
properties and activity.

## Start here

- `src/domain/service.rs` + `src/domain/service/reads.rs`: lifecycle and
  reads; `src/domain/service/lifecycle.rs` for trusted import reads.
- `src/domain/models.rs`, `src/domain/assignees.rs`,
  `src/domain/history.rs`, `src/domain/activity.rs`.
- `src/outbound/pg_initiative_repo.rs` (+ `src/outbound/pg_initiative_repo/`):
  the Postgres adapter, split by operation.
- `src/inbound/axum_router/` (REST, including `page` and `activity`) and
  `src/inbound/toolset/` (AI tools).
- `fixtures/initiative_test_data.sql`: repo test seed data.

## Scope

- Not here: GraphQL → `crates/graphql_initiative`; descriptions (collab
  surface) → `crates/initiative_description`.

## Recipes

- Field or lifecycle rule: `src/domain/models.rs` → `src/domain/service.rs`
  → `src/outbound/pg_initiative_repo.rs` → the `src/inbound/` surface.
- Toolset action: `src/inbound/toolset/<area>.rs` → `src/domain/service.rs`.

## Checks

- `cargo test -p initiative --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Reads check a project's tasks together through
  `InitiativeResources::view_documents`, never one task at a time.
- An update that removes members or changes sharing reads the audience
  before and after, uncached (`get_current_entity_users`, including the
  owner's team under a `TEAM` link), and names lost users on
  `initiative.updated` (`lost_access`). A failed read never fails the write.
- `src/inbound/axum_router/update.rs` refuses share changes from a scoped
  agent session (`agent_correlation::context::refuse_sharing`); member and
  assignee grants are checked where written
  (`entity_access_db_utils::scoped_grants`). A new sharing field joins the
  route check.
- `src/inbound/axum_router/appearance.rs` needs Edit; appearance writes use
  `activity::AppearanceUpdate` in the repository transaction and never change
  timestamps or activity ranking.
- `create_imported` is the trusted import path (ledger id, exact
  `InitialLinkShare`); replays verify initial property values and fail rather
  than overwrite edits. Initiatives are deleted permanently.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Skill:
  `cloud-storage-hexagonal-architecture`
