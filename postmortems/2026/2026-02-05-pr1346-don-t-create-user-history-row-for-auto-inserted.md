---
pr: 1346
title: "fix(email): Don't create user_history row for auto-inserted attachments"
date: 2026-02-05
area: "email"
crates: []
paths:
  - "js/app/packages/service-clients/service-storage/generated/schemas/createDocumentRequest.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "rust/cloud-storage/document_storage_service/src/api/documents/create_document/create_document_handler.rs"
  - "rust/cloud-storage/document_storage_service/src/api/documents/create_document/create_document_v2.rs"
  - "rust/cloud-storage/document_storage_service/src/api/documents/create_task.rs"
  - "rust/cloud-storage/email_service/src/bin/backfill_gmail_attachments/upload.rs"
  - "rust/cloud-storage/email_service/src/util/upload_attachment.rs"
  - "rust/cloud-storage/model/src/document/response/mod.rs"
severity: user-facing
source: enriched
---

# fix(email): Don't create user_history row for auto-inserted attachments

[#1346](https://github.com/macro-inc/macro/pull/1346), merged 2026-02-05.

## Symptom

Attachments uploaded during email sync or backfill showed up in viewed history even when the user never opened them.

## Root cause

`create_document_v2.rs` hard-coded `skip_history: false` when creating the document.

## Fix

Added a default-false `skip_history` option to `CreateDocumentRequest` and passed it through the create handler. The email backfill and regular attachment upload paths set it to true.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
