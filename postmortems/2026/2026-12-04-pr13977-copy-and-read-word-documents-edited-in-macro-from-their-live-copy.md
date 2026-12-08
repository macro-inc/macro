---
pr: 13977
title: "fix(documents): copy and read Word documents edited in Macro from their live copy"
date: 2026-12-04
area: "documents"
crates:
  - "ai_tools"
  - "document_storage_service"
  - "documents"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/domain/ports/sync.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/documents/src/outbound/document_sync.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "postmortems/2026/2026-12-04-pr13977-copy-and-read-word-documents-edited-in-macro-from-their-live-copy.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/documents/pre_save.rs"
  - "services/document_storage_service/src/api/documents/save_document/save_document_handler.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---

# fix(documents): copy and read Word documents edited in Macro from their live copy

[#13977](https://github.com/macro-inc/macro/pull/13977), merged 2026-12-04.

## Symptom

A copy of a Word document edited in Macro opened as the original upload, losing the edits; its text (`/text-content`, chat attachments, `ReadContent`) was the upload's too.

## Root cause

Edits to an uploaded `.docx` live only in its collaborative room in
sync-service (`wordBlocks`/`wordParts`). Nothing writes them back to the
document's stored parts, converted PDF or extracted text, and the server
readers read only those; only the Word AI tools and the browser editor read
the room. A copy copied the parts and the PDF but not the room; text came from the upload's PDF.

## Fix

Behind the same flag, a copy copies the room (not for a copy of an earlier
version), and `get_document_text` returns the room's paragraphs. New parts
for a Word document with a room are refused (409) at save and presave
instead of being dropped.

## How it was found

Code reading while designing server-side reads of Office documents
(MACRO-8024): every server reader of an uploaded Word document was traced to
its source.

## Prevention

Service tests: a copy of a document with a room calls the room copy with
the requested version (and not without a room or with the flag off), and
text of a Word document with a room has the second peer's edits. Both fail
without the fix.

## Prior art

- #8890: added the server-side seed of a Word room from the upload; this is
  the other half, reading the room back out.
- #8372: an export's cache key must change with its content; live exports are
  keyed by room version and engine revision.
- #8551: added Duplicate to the Word file menu, which made the copy path
  reachable.
- #9115: stored keys need an expiry; live files live under `temp_files/`,
  which the bucket expires after a day.
