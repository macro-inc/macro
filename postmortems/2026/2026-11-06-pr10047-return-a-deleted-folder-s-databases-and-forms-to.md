---
pr: 10047
title: "fix(projects): return a deleted folder's databases and forms to the root"
date: 2026-11-06
area: "projects"
crates:
  - "ai_tools"
  - "databases"
  - "document_storage_service"
  - "forms"
  - "macro_db_client"
  - "projects"
  - "web"
paths:
  - ".sqlx/query-089f5991e62e2b4e798c654227f1e207ce479d3f050f7ef9cdc8ba3e6720c313.json"
  - ".sqlx/query-0c6e22e66a50f35c17343dcd3b8858fda35d9c23d14ce30e9e06407d8b562087.json"
  - "apps/web/src/features/entity/queries/dss.test.tsx"
  - "apps/web/src/features/entity/queries/dss.ts"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/databases/AGENTS.md"
  - "crates/databases/src/outbound/pg_databases_repo.rs"
  - "crates/databases/src/outbound/pg_databases_repo/folders.rs"
  - "crates/databases/src/outbound/pg_databases_repo/test/folders.rs"
  - "crates/forms/AGENTS.md"
  - "crates/forms/src/outbound/pg_forms_repo.rs"
  - "crates/forms/src/outbound/pg_forms_repo/folders.rs"
  - "crates/forms/src/outbound/pg_forms_repo/test/folders.rs"
  - "crates/macro_db_client/migrations/20261106205212_unfile_from_trashed_folders.sql"
  - "crates/macro_db_client/tests/unfile_from_trashed_folders.rs"
  - "crates/projects/AGENTS.md"
  - "crates/projects/src/domain/duplicate/test.rs"
  - "crates/projects/src/domain/entity_mutation.rs"
  - "crates/projects/src/domain/ports.rs"
  - "crates/projects/src/domain/service.rs"
  - "crates/projects/src/domain/service/purge_owned.rs"
  - "crates/projects/src/domain/service/tests.rs"
  - "docs/agent-guide/files.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/outbound/filed_items.rs"
  - "services/document_storage_service/src/outbound/mod.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(projects): return a deleted folder's databases and forms to the root

[#10047](https://github.com/macro-inc/macro/pull/10047), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

After a folder was deleted, a database or form that had been filed in it still showed that folder's chip in Drive, even after a full reload. Moving a folder to the trash marks its documents, chats and subfolders deleted, but databases and forms are not trashed with their folder. Their `project_id` kept pointing at the trashed folder, along with the grants it passed down. Only a permanent purge cleared the link, through the `ON DELETE SET NULL` foreign key.

## Fix

- **Owner crates unfile their own rows.** Each takes the team-share guard, clears `project_id` for items filed directly in the given folders, and drops the grants inherited from those folders and the folders above them, in one transaction:
  - `databases`: `PgDatabaseFolders::unfile_from_projects`.
  - `forms`: `PgFormsRepo::unfile_from_projects`. This includes trashed forms, so restoring one never puts it back into a trashed folder.
- **Projects calls them through a port.** `soft_delete_project` calls a new `FiledItemsUnfiler` port with every trashed folder id after the trash commits. DSS implements the port over the two repositories, so each crate keeps owning its `project_id` writes. `ai_tools` never trashes folders and gets `UnavailableFiledItemsUnfiler`, which fails loudly if called.
- **Data migration.** Databases and forms already filed in a trashed folder go back to the root and lose their inherited grants. An item filed in one folder can only have inherited grants from that folder's chain, so every `granted_from_project_id` row on such an item goes.
- **Web.** Deleting a folder re-reads the database and form lists, so the chip clears without a reload.
- **Docs.** `docs/agent-guide/files.md`, plus the `projects`, `databases` and `forms` `AGENTS.md` files.

Decisions:
- Trashing a folder returns its databases and forms to the root rather than trashing them. That is what purging the folder already did, and what the folder migrations describe. Restoring the folder does not file them again.
- The unfile runs after the trash commits, like the search-index and event side effects in the same function. A new item can't be filed into a trashed folder, so nothing slips in between. A failure is logged with the folder ids, and the folder stays trashed.
- Documents in a deleted folder are trashed with it, so they show no stale chip.
- Email threads have the same stale link: they aren't trashed with their folder either. Their folder grants go through the entity-access management service rather than the email repository, so they're left for a follow-up PR.

MACRO-4971

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/entity/queries/dss.test.tsx`
- `crates/macro_db_client/tests/unfile_from_trashed_folders.rs`
- `crates/projects/src/domain/service/tests.rs`

## Prior art

_not recorded_
