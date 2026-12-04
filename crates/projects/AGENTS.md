# projects

## What it is

Part of the Projects feature (folder organization for documents and other
entities). Owns the project entity: hierarchy, sharing/team-share policy,
soft delete/restore/purge, and bulk upload into a project tree.

## Start here

- `src/domain/ports.rs`: `ProjectRepo`, `ProjectService`, and the upload/search
  ports — start here to see the contract before the implementation.
- `src/domain/service.rs`: the concrete service (access checks, team-share
  authorization, soft-delete/restore/purge, bulk upload orchestration).
  Soft delete trashes a folder's documents and chats; its databases and forms
  return to the root through the `FiledItemsUnfiler` port, which DSS
  implements over the databases and forms repositories.
- `src/domain/service/lifecycle.rs`: `ProjectLifecycleReads` supplies physical
  folder existence/trash facts independently of viewer permissions; read
  failures propagate through the owning repository capability.
- `src/domain/events.rs`: the `ProjectMacroEvent` variants published to the
  event broker.
- `src/domain/duplicate.rs`: folder duplication (`ProjectDuplicator`, the
  `DuplicateEntity` impl). It recreates subfolders here and copies documents
  and chats through the `ProjectContentCopier` port, which DSS implements
  over the documents and chat capabilities.
- `src/outbound/pg_project_repo.rs`, `src/outbound/dynamo_bulk_upload.rs`,
  `src/outbound/s3_upload_urls.rs`, `src/outbound/sqs_search_indexer.rs`:
  the adapters behind those ports.

## Scope

- Owns: project CRUD, hierarchy, team-share authorization for projects,
  folder duplication, and bulk-upload-into-project orchestration.
- Not here: generic item access/sharing primitives → `entity_access`,
  `entity_access_management`; property values on a project → `properties`.

## Boundaries

- Depends on: `entity_access`, `entity_access_management`, `entity_mutation`,
  `macro_event_broker`, `model_owner`, `models_permissions`.
- Used by: `ai_tools` (project tools), `soup_realtime`,
  `services/deleted_item_poller_service`, `services/search_processing_service`.

## Recipes

- Add a mutation route: `src/domain/ports.rs` (`ProjectService` method) →
  `src/domain/service.rs` → `src/inbound/axum_router.rs`.
- Add an AI tool: `src/inbound/toolset.rs` → the `ai_tools` feature gate in
  `Cargo.toml`.
- Copy a folder tree in from elsewhere (an import): create each folder with
  `ProjectService::create_project_dated_by_contents`. It starts never edited
  and leaves its parent alone; documents created in it with their own dates
  date it and the folders above it. Pass an exact initial link-share override
  for personal imports; `InitialLinkShare::EntityDefault` retains defaults.
  `folder_has_explicit_grant` reads the explicit grants a child would inherit
  from the folder and its ancestors; the caller holds an Edit receipt.
  `folder_has_team_edit_grant` checks the actual owner's current team's direct
  Edit grant, including legacy grants so imports can reuse legacy shared folders without adding access.

## Tool contracts

- AI project tools omit legacy chat targets and results; agent-session lifecycle and sharing belong to `agent_session`.

## Gotchas

- Folder duplication copies at most `MAX_PROJECT_DUPLICATE_ENTRIES` subfolders,
  documents, and chats, and discards the whole copy if any part fails.
  It returns the root first, followed by effects for each copied descendant.
  Email threads are filed by a link on the thread, not owned by the folder,
  so they stay with the source.
- The bulk-upload extractor registers a whole folder in one request through
  `internal_upload_router`, which DSS mounts only on its internal router with
  a 32 MiB body limit; the user-facing `/projects/upload` keeps axum's 2 MiB
  default. `GET /projects/upload_extract/{request_id}` reports the caller's own
  request status and the extractor's stored/failed counts.

- Folder trash, restore and purge write every item in the tree in one
  transaction, with set-based entity-registry writes. The REST handlers (and
  DSS's GraphQL entity mutations) run them on their own task, so a dropped
  request cannot cancel one partway or stop a purge's document cleanup after
  it commits. The purge enqueues document deletes eight SQS batches at a time.
- `edit_project.rs` refuses a share permission change from a scoped agent
  session (`agent_correlation::context::refuse_sharing`, 403); a new sharing
  field that isn't a grant joins that check. Creating a folder in, or moving
  one under, another calls `project_grants::refuse_filing_in` in the
  transaction that writes `parentId`.
- Backing folders (`"Project".initiative_id IS NOT NULL`) belong to native
  initiatives: direct trash/purge/duplicate on a backing folder is rejected so
  lifecycle flows through the initiative service, while renaming or reparenting
  a backing folder stays synchronized with its initiative and checks ancestor
  cycles. Per-item parent-access inheritance overrides live in
  `entity_access_inheritance_override` and are respected during container grant
  propagation and moves.

## Checks

- `cargo test -p projects` (`SQLX_OFFLINE` unset; requires local MacroDB).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
