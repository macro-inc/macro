# projects

## What it is

Part of Projects (folder organization for documents and other entities):
the project entity's hierarchy, sharing and team-share policy, soft
delete/restore/purge, duplication, and bulk upload into a project tree.

## Start here

- `src/domain/ports.rs`: `ProjectRepo`, `ProjectService` and the upload and
  search ports; read the contract before the implementation.
- `src/domain/service.rs`: access checks, team-share authorization, trash,
  restore, purge and bulk upload orchestration.
- `src/domain/service/lifecycle.rs`: `ProjectLifecycleReads`, physical
  existence and trash facts independent of viewer permissions.
- `src/domain/duplicate.rs`: `ProjectDuplicator`; content copies go through
  the `ProjectContentCopier` port, which DSS implements.
- `src/domain/events.rs`: `ProjectMacroEvent` variants.
- `src/outbound/pg_project_repo.rs` and the Dynamo, S3 and SQS adapters.

## Scope

- Not here: generic access and sharing → `crates/entity_access`,
  `crates/entity_access_management`; project property values →
  `crates/properties`; agent-session lifecycle and sharing →
  `crates/agent_session`.

## Recipes

- Mutation route: `ProjectService` method in `src/domain/ports.rs` →
  `src/domain/service.rs` → `src/inbound/axum_router.rs`.
- AI tool: `src/inbound/toolset.rs` (feature `ai_tools`); tools omit legacy
  chat targets.
- Import a folder tree: create each folder with
  `ProjectService::create_project_dated_by_contents` (dated by its contents,
  parent untouched); pass an exact `InitialLinkShare` for personal imports.
  `folder_has_explicit_grant` and `folder_has_team_edit_grant` let imports
  reuse shared folders without adding access.

## Checks

- `cargo test -p projects` (`SQLX_OFFLINE` unset; local MacroDB).

## Gotchas

- Trash, restore and purge write the whole tree in one transaction and run
  on their own task, so a dropped request can't cancel one partway or skip a
  purge's document cleanup after commit. Databases and forms return to the
  root (`FiledItemsUnfiler`) rather than being trashed.
- Duplication is capped (`MAX_PROJECT_DUPLICATE_ENTRIES`) and all-or-nothing;
  email threads stay with the source (they are linked, not owned).
- Bulk upload's `internal_upload_router` is mounted only on DSS's internal
  router (32 MiB body limit); user-facing `/projects/upload` keeps 2 MiB.
- Share changes from a scoped agent session are refused
  (`agent_correlation::context::refuse_sharing` in `edit_project.rs`); a new
  sharing field joins that check. Filing a folder under another calls
  `project_grants::refuse_filing_in` in the transaction writing `parentId`.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
