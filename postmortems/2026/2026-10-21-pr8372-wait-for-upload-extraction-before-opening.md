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
source: enriched
---

# fix(docx): wait for upload extraction before opening documents

[#8372](https://github.com/macro-inc/macro/pull/8372), merged 2026-10-21.

## Symptom

Opening a DOCX while its upload was processing could make later attempts fail after extraction finished.

## Root cause

The DSS export path zipped an empty extraction parts list and cached it under the document ID, allowing later opens to reuse the empty archive.

## Fix

`documents/src/domain/docx_export` checks readiness and returns HTTP 409 while parts are absent. The export cache incorporates part paths and hashes. `docx-original.ts` and the editor query retry processing responses for a bounded time.

## How it was found

A trace showed a 22-byte empty ZIP published before extraction finished and reused later.

## Prevention

`crates/documents/src/domain/docx_export/test.rs`, `services/document_storage_service/src/outbound/docx_export/test.rs`, and `apps/web/src/features/block-write/browser-test/upload.browser.e2e.ts` cover readiness, cache bypass, and same-tab recovery.

## Prior art

None found.
