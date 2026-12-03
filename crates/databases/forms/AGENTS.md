# forms

## What it is

Backs the Forms feature: questionnaires that are views of a database table.
This crate owns form presentation, collaborative authoring, sharing, and the
response ledger; answers land as rows of the table through the `databases`
service.

## Start here

- `core/src/service.rs`: the service — submodules are the use cases
  (`answers`, `create`, `drafts`, `layout`, `lifecycle`, `sharing`, `submit`);
  all authorization policy beyond receipt minting lives here.
- `core/src/authoring.rs`: deterministic authoring workflows and the layout
  edit model — Loro owns live draft content, `core/src/drafts.rs` is the
  validated relational projection the repository stores.
- `outbound/src/wiring.rs`: the one Postgres assembly every host builds from.
- `inbound/src/axum_router.rs` / `inbound/src/toolset.rs`: HTTP router and AI
  authoring tools.
- `set_appearance` replaces entity-owned icon/color metadata under Edit access, preserves content dates, and commits history-only activity in the same transaction.

## Scope

- Owns: form layout, authoring, sharing/audience, drafts, and submission
  ledger. Answer storage itself is the referenced database table.
- Not here: generic database row/column storage → `crates/databases/databases`; the
  Loro document mechanics → `crates/documents/collab_surface`.

## Boundaries

- Core contracts: `databases_core`, `entity_access_core`, `forms_types`,
  `databases_types`, `macro_event_broker_core`, `activity_core`.
- Adapters: `databases` (ports), `collab_surface_core` (ports), `entity_access`,
  `static_file_service_client` (feature `static_files`: branding images must
  be the setter's own image uploads; `outbound/src/static_file_images.rs`).
- Used by: `document_storage_service`, `agent_tools`.

## Recipes

- Add a layout field: `core/src/authoring/models.rs` → `core/src/authoring/edit.rs`
  → `core/src/authoring/validate.rs` → `outbound/src/collaborative_layout.rs`.
- Add an AI authoring tool: `inbound/src/toolset.rs` → `core/src/authoring/workflow.rs`.
- Change section rules (gates, a questions section's `showWhen` branching):
  `forms_types` → `core/src/service/layout.rs` (`validate_layout`,
  `gates_fit_table`) → `core/src/service/answers.rs` (`evaluate`) →
  `core/src/authoring/validate.rs` → `outbound/src/pg_forms_repo/layout.rs`.
  A skipped section's answers are ignored and count as unanswered.
- Add a submission rule: `core/src/service.rs` (`submit`/`answers` modules)
  → `outbound/src/pg_forms_repo.rs`.

## Checks

- `cargo test -p forms_core` for policy and collaboration.
- `cargo test -p forms_core` for the repository-backed
  collaboration namespace regression against the canonical adapter source.
- `cargo test -p forms_inbound --all-features` for routes and tools.
- `cargo test -p forms_outbound --all-features` (`SQLX_OFFLINE` unset) for
  PostgreSQL and gateway adapters, using separately allocated test resources.
- `cargo test -p forms_core -p forms_inbound -p forms_outbound --all-features` for family-wide coverage.

## Gotchas

- An anonymous form (`forms.anonymous`) keeps who responded in
  `form_submission_receipts` (no response, row or time) and writes ledger
  entries with no respondent, a random v4 id and the day only. Nothing may
  join the two: no span, log, event or row author names a voter next to a
  response.
- A form is filed in a folder on its own (`forms.project_id`, `MoveEntity`,
  owner only); its database stays where it is. The move checks the new folder
  with `project_grants::refuse_filing` before it swaps the inherited grants,
  which reach the database through form access, like any form grant.
  Trashing the folder returns the form to the root without those grants
  (`PgFormsRepo::unfile_from_projects`, through projects' `FiledItemsUnfiler`).
- `POST /forms` attributes the creation to the SDK token's `agent_id` (code
  mode), like the native tool, so channel delivery shares a poll an agent
  posts; access checks still run as the plain user.

## Related

- Skills: `collab-surface-core`, `database-core` · Rules: `.agents/rules/rust/architecture.md`
