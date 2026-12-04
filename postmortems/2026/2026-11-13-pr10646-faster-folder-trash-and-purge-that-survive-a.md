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
source: enriched
---

# fix(drive): faster folder trash and purge that survive a dropped request

[#10646](https://github.com/macro-inc/macro/pull/10646), merged 2026-11-13.

## Symptom

Large folder trash, restore, or purge requests were slow, and disconnecting the client could interrupt the operation.

## Root cause

The service mutated entity registry entries one at a time and sent purge queue batches sequentially. The request handler owned the operation lifetime.

## Fix

Bulk-update registries through `entity_registry_db_utils` and publish purge batches with bounded concurrency. Spawn the transactional work so it survives a client disconnect, and show Delete as pending while the web request runs.

## How it was found

Traces for a 10,000-file folder showed repeated registry deletion calls and slow sequential queue batches.

## Prevention

Added bulk registry coverage in `entity_registry_db_utils/src/test.rs` and operation coverage in `projects/src/inbound/axum_router/tests.rs` and `document_storage_service/src/service/entity_mutation/test.rs`.

## Prior art

None found.
