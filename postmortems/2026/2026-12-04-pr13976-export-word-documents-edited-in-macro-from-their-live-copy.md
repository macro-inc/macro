---
pr: 13976
title: "fix(documents): export Word documents edited in Macro from their live copy"
date: 2026-12-04
area: "documents"
crates:
  - "document_storage_service"
  - "documents"
  - "sdk"
  - "sync_service"
  - "sync_service_client"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/getSnapshotRequest.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/getSnapshotRequestMode.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-sync/generated/http/schemas/snapshotMode.ts"
  - "apps/web/src/lib/service-clients/service-sync/openapi.json"
  - "crates/documents/AGENTS.md"
  - "crates/documents/Cargo.toml"
  - "crates/documents/src/domain.rs"
  - "crates/documents/src/domain/docx_export.rs"
  - "crates/documents/src/domain/docx_export/test.rs"
  - "crates/documents/src/domain/docx_live.rs"
  - "crates/documents/src/domain/ports.rs"
  - "crates/documents/src/domain/word_document/test.rs"
  - "crates/documents/src/outbound.rs"
  - "crates/documents/src/outbound/docx_live_flag.rs"
  - "crates/sync_service_client/AGENTS.md"
  - "crates/sync_service_client/src/document_state.rs"
  - "crates/sync_service_client/src/document_state/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "postmortems/2026/2026-12-04-pr13976-export-word-documents-edited-in-macro-from-their-live-copy.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/api/documents/export_document.rs"
  - "services/document_storage_service/src/outbound/docx_export.rs"
  - "services/document_storage_service/src/outbound/docx_export/test.rs"
  - "services/document_storage_service/src/server.rs"
  - "services/sync_service/AGENTS.md"
  - "services/sync_service/src/domain/models.rs"
  - "services/sync_service/src/inbound/durable_object.rs"
  - "services/sync_service/src/inbound/worker.rs"
  - "services/sync_service/src/state.rs"
  - "services/sync_service/src/state/test.rs"
severity: user-facing
source: written
---

# fix(documents): export Word documents edited in Macro from their live copy

[#13976](https://github.com/macro-inc/macro/pull/13976), merged 2026-12-04.

## Symptom

Downloading a Word document edited in Macro through `/documents/{id}/export` (the file list, the SDK's `bytes()`) returned the original upload without the edits.

## Root cause

Edits to an uploaded `.docx` live only in its collaborative room in
sync-service (`wordBlocks`/`wordParts`). Nothing writes them back to the
document's stored parts, converted PDF or extracted text, and the server
readers read only those; only the Word AI tools and the browser editor read
the room. The export zipped the upload's parts.

## Fix

Behind the `docx-live-export` flag (off by default, per owner), the export
builds the `.docx` from the room's current state (sync-service `/snapshot`
with `mode: state`), cached by room version in `temp_files/`, at most four
builds per task. Without a room, or with the flag off, the upload is
exported as before.

## How it was found

Code reading while designing server-side reads of Office documents
(MACRO-8024): every server reader of an uploaded Word document was traced to
its source.

## Prevention

`docx_export` domain tests reproduce the stale export (a room ahead of the
upload must be exported) and fail without the fix; the Loro reader is tested
against rooms the web editor wrote (`docx_engine/tests/fixtures/loro`).

## Prior art

- #8890: added the server-side seed of a Word room from the upload; this is
  the other half, reading the room back out.
- #8372: an export's cache key must change with its content; live exports are
  keyed by room version and engine revision.
- #8551: added Duplicate to the Word file menu, which made the copy path
  reachable.
- #9115: stored keys need an expiry; live files live under `temp_files/`,
  which the bucket expires after a day.
