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
source: enriched
---

# fix(projects): return a deleted folder's databases and forms to the root

[#10047](https://github.com/macro-inc/macro/pull/10047), merged 2026-11-06.

## Symptom

A database or form could keep showing a trashed folder in Drive after reload.

## Root cause

Folder trash did not delete databases or forms, so their `project_id` and inherited access persisted until permanent purge.

## Fix

Unfile surviving databases and forms when their folder becomes unavailable, and clear references to existing trashed folders. Invalidate the Drive list queries after folder deletion.

## How it was found

_not recorded_

## Prevention

Added folder coverage in the databases and forms repository `test/folders.rs` files and in `macro_db_client/tests/unfile_from_trashed_folders.rs`.

## Prior art

None found.
