# initiative

## What it is

Belongs to tasks/project management: initiatives are a named grouping of
tasks. This crate owns initiative lifecycle, assignment policy, sharing,
properties, and activity.

## Start here

- `src/domain/service.rs` + `src/domain/service/reads.rs`: lifecycle and read
  logic. Reads check a project's tasks together through
  `InitiativeResources::view_documents`, never one task at a time.
- `src/domain/service/lifecycle.rs`: `InitiativeLifecycleReads` supplies physical
  identity existence to trusted imports without viewer access. Initiatives use
  permanent deletion; import-domain policy renews missing project generations.
- `src/domain/models.rs`: `Initiative`, `InitiativeError`.
- `src/domain/assignees.rs`, `src/domain/history.rs`, `src/domain/activity.rs`:
  assignment policy, change history, and activity recording.
- `src/outbound/pg_initiative_repo.rs` (+ `create.rs`, `list.rs`, `members.rs`,
  `share.rs`): the Postgres adapter, split by operation.
- `src/inbound/toolset/`: AI toolset surface (lifecycle, reads, sharing).
- `src/inbound/axum_router/`: REST surface (create/get/list/update/delete, the
  filtered `page` with properties and progress, and the `description` read), plus
  `activity.rs`, `GET /initiatives/{id}/activity` over
  `InitiativeHistory::read_range` with its own router state; `ReadInitiativeActivity`
  shares `read_range`.
- `axum_router/appearance.rs` uses Edit access for atomic icon/color and history updates; identity reads include overrides without changing timestamps or activity ranking.
- `fixtures/initiative_test_data.sql`: seed data for repo tests.

## Scope

- Owns: initiative CRUD, assignment, sharing, properties, and activity.
- Not here: the GraphQL surface → `crates/graphql_initiative`; initiative
  descriptions (collab surface) → `crates/initiative_description`.

## Boundaries

- Depends on: `entity_access` (ports), `activity`, `models_permissions`,
  `macro_event_broker`/`macro_event_topics`, optionally `properties` /
  `system_properties` (feature `resources`).
- Used by: `graphql_initiative`, `ai_tools`, `initiative_description`,
  `agent_trigger`, `messages`, `soup_realtime`.

## Recipes

- Add a field or lifecycle rule: `src/domain/models.rs` →
  `src/domain/service.rs` → `src/outbound/pg_initiative_repo.rs` → the
  relevant `src/inbound/` surface (`toolset/` or `axum_router/`).
- Add a toolset action: `src/inbound/toolset/<area>.rs` →
  `src/domain/service.rs`.

Appearance writes use `activity::AppearanceUpdate` in the repository transaction;
realtime appearance events do not re-ingest history.

## Checks

- `cargo test -p initiative --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- An update that removes members or changes sharing reads the initiative's
  audience before and after the write, uncached
  (`InitiativeResources::audience`, backed by
  `EntityAudienceLookup::get_current_entity_users`: its grants, plus the owner's
  team while its link share is `TEAM`). It names the users it left out on
  `initiative.updated` (`lost_access`), so Soup realtime removes the initiative
  from their lists. A failed read never fails the write; the event then names
  no one.
- `axum_router/update.rs` refuses share permission changes from a scoped
  agent session (`agent_correlation::context::refuse_sharing`, 403). Member
  and assignee grants are checked where they are written
  (`entity_access_db_utils::scoped_grants`): only people who already have
  access can be added, and nobody can be removed. A new sharing field that
  isn't a grant joins the route check.
- Each initiative owns a 1:1 backing Drive folder (`"Project".initiative_id`
  with partial unique index `project_initiative_id_unique_idx`). Create
  provisions it atomically (with optional `parent_folder_id`), rename syncs its
  name, move updates its `parentId` with ancestor cycle checks and parent-grant
  reconciliation, share/member changes mirror grants onto the backing folder's
  container subtree, and delete reparents direct children up to the project's
  parent folder before removing the backing row (never cascading data loss).
  Legacy projects lazily provision via `ensure_backing_folder` /
  `ensureInitiativeFolder`.

## Related

- Rules: `.agents/rules/rust/architecture.md`
- Skill: `cloud-storage-hexagonal-architecture`

`create_imported` is the trusted workspace-import creation path: it accepts a
ledger-derived id, complete source markdown and the canonical
`models_permissions::share_permission::InitialLinkShare`. Personal imports pass
`Exact(Off)`; shared imports pass `EntityDefault`.
It checks attribution and owner before reusing an existing project. Replays verify
all requested initial values through the properties service before acknowledgement;
missing, changed, or unreadable values fail without overwriting existing edits.
Interactive creation keeps its existing generated ids and description limits.
