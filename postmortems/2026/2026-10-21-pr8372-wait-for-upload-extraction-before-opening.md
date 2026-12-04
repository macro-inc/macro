---
pr: 8372
title: "fix(docx): wait for upload extraction before opening documents"
date: 2026-10-21
area: "docx"
crates:
  - "document_storage_service"
  - "documents"
  - "sdk"
  - "sdk-docs"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-write/browser-test/README.md"
  - "apps/web/src/features/block-write/browser-test/fixture.tsx"
  - "apps/web/src/features/block-write/browser-test/upload.browser.e2e.ts"
  - "apps/web/src/features/block-write/queries/docx-document.test.ts"
  - "apps/web/src/features/block-write/queries/docx-document.ts"
  - "apps/web/src/features/block-write/queries/docx-original.ts"
  - "apps/web/src/features/block-write/queries/docx-session.ts"
  - "apps/web/src/features/block-write/queries/keys.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.ts"
  - "crates/documents/AGENTS.md"
  - "crates/documents/src/domain.rs"
  - "crates/documents/src/domain/docx_export.rs"
  - "crates/documents/src/domain/docx_export/test.rs"
  - "docs/agent-guide/documents.md"
  - "packages/sdk-docs/reference/generated/storage/types.gen/type-aliases/ExportDocumentErrors.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/Cargo.toml"
  - "services/document_storage_service/src/api/documents/export_document.rs"
  - "services/document_storage_service/src/api/documents/location.rs"
  - "services/document_storage_service/src/outbound/docx_export.rs"
  - "services/document_storage_service/src/outbound/docx_export/test.rs"
  - "services/document_storage_service/src/outbound/mod.rs"
  - "services/document_storage_service/src/service/cloudfront.rs"
  - "services/document_storage_service/src/service/mod.rs"
severity: user-facing
source: backfilled
---

# fix(docx): wait for upload extraction before opening documents

[#8372](https://github.com/macro-inc/macro/pull/8372), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Clicking a DOCX while its upload is still processing can fail every later open. The first editor open correctly sees that no collaboration state exists, then asks DSS for the original file. DSS previously zipped an empty parts list and cached that empty archive under the document ID.

The [failing dev trace](https://us5.datadoghq.com/apm/trace/97cebbc7fcba4431d82589e9a579ac52) shows a 22-byte empty ZIP published before extraction finished. A later open reused that cached export.

## Fix

- Check extraction readiness in the documents domain using the primary database and the existing view-access receipt. Return 409 with `Retry-After: 1` while parts are absent, without creating an archive.
- Key exported archives by their part paths and content hashes. This bypasses poisoned legacy S3/CDN entries and keeps exports tied to the source version.
- Keep an early editor open loading and retry processing responses for up to 30 seconds. Preserve other error codes, trace the wait and retry outcome, and show a processing message if the wait expires.
- Cover the race, legacy cache bypass, incomplete downloads, retry deadline, and same-tab recovery with regression tests. Update the Word editor walkthrough and module guides.

The browser fixture renders the sample DOCX after a processing response, without reopening:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-write/browser-test/README.md`
- `apps/web/src/features/block-write/browser-test/fixture.tsx`
- `apps/web/src/features/block-write/browser-test/upload.browser.e2e.ts`
- `apps/web/src/features/block-write/queries/docx-document.test.ts`
- `apps/web/src/lib/service-clients/service-storage/util/downloadExportedDocument.test.ts`

## Prior art

_not recorded_
