---
pr: 10646
title: "fix(drive): faster folder trash and purge that survive a dropped request"
date: 2026-11-13
area: "drive"
crates:
  - "document_storage_service"
  - "entity_registry"
  - "entity_registry_db_utils"
  - "projects"
  - "web"
paths:
  - ".sqlx/query-d5f6c87d68a0e4b14262ee0c234eb114b1082f9a6cc347c22afef8d4a93a2e16.json"
  - ".sqlx/query-da4091e78791813d082b117e9ee384d816455384c8efd4aec19a8a43f2f2579f.json"
  - ".sqlx/query-f898edd7d7dbabe7edc9fb7279e9995ae4e64c926da61e9438614fa1a6bad7d8.json"
  - "apps/web/src/features/entity/bulk-edit/BulkDeleteView.tsx"
  - "crates/entity_registry/entity_registry_db_utils/AGENTS.md"
  - "crates/entity_registry/entity_registry_db_utils/src/lib.rs"
  - "crates/entity_registry/entity_registry_db_utils/src/test.rs"
  - "crates/projects/AGENTS.md"
  - "crates/projects/src/domain/entity_mutation.rs"
  - "crates/projects/src/domain/service.rs"
  - "crates/projects/src/inbound/axum_router/delete_project.rs"
  - "crates/projects/src/inbound/axum_router/revert_delete_project.rs"
  - "crates/projects/src/inbound/axum_router/tests.rs"
  - "crates/projects/src/outbound/pg_project_repo/delete.rs"
  - "crates/projects/src/outbound/pg_project_repo/revert_delete.rs"
  - "crates/projects/src/outbound/sqs_search_indexer.rs"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/service/entity_mutation.rs"
  - "services/document_storage_service/src/service/entity_mutation/test.rs"
severity: user-facing
source: backfilled
---

# fix(drive): faster folder trash and purge that survive a dropped request

[#10646](https://github.com/macro-inc/macro/pull/10646), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Folders of up to 10,000 files can now be uploaded, and working on one that size was slow and fragile. Measured on dev with a 10,000-file folder (374 subfolders):

| Operation | Idle database | Busy database |
| --- | --- | --- |
| Move to Trash (Drive Delete) | 7 s | 61-67 s |
| Restore | 12 s | |
| Permanent delete | 103 s | 173-330 s |

A traced 330 s purge split into 74 s of bulk statements, 119 s deleting the entity-registry row of each of the 10,374 items one round trip at a time, 117 s deleting the Document, Chat and Project rows, and 18 s after the commit, mostly 1,000 SQS batches sent one after another. Trash and restore spend most of their time in the same kind of per-item registry loop.

With this change, on a local stack holding the same tree (373 folders, 10,000 documents), Move to Trash takes 0.55-0.67 s end to end (`project.trash` span 0.40-0.51 s), restore 0.9-1.1 s, and permanent delete 5.5 s.

Long requests also fail badly. When the client goes away (a closed tab, a network change, a deploy replacing the task), DSS drops the handler. A purge then rolls back after minutes of work, or, if it already committed, never sends the document deletes that follow the commit. The ALB is not the problem: its idle timeout is 3600 s, and a 67 s request completed.

## Fix

```
before: tx { bulk SQL, 10,374 x DELETE FROM entity WHERE id = $1 } -> 1,000 sequential SQS batches -> respond
after:  spawned task: tx { bulk SQL, DELETE FROM entity WHERE id = ANY($1) } -> SQS batches 8 at a time -> respond
```

Each operation keeps its single transaction, so a trash, restore or purge still applies to the whole tree or not at all. The handler waits for the spawned task, as folder duplication already does, so the response still reports the true outcome.

While it runs, the web app's Delete dialog shows the Delete button's loading state and ignores repeat presses, then closes with the existing toast. Restore and permanent delete have no folder control in the web app; API and SDK callers get the same responses as before, sooner.

When the client leaves before the response, the task still finishes. A refresh shows the result: the folder is gone, or unchanged if the transaction failed. That failure is recorded on the `project.trash` / `project.restore` / `project.purge` span and logged, as before. A document-delete batch that fails after a purge commits is logged and counted in `batch.failed_count`. The purge still reports success, because the rows are gone, the same as before this change, and the other batches are still sent.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/projects/src/inbound/axum_router/tests.rs`

## Prior art

_not recorded_
