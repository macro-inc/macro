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
source: backfilled
---

# fix(email): Don't create user_history row for auto-inserted attachments

[#1346](https://github.com/macro-inc/macro/pull/1346), merged 2026-02-05.

## Symptom

When email attachments are automatically uploaded to the document storage service (either via the backfill job or during normal email sync), they were creating `user_history` records as if the user had viewed them. This polluted the user's view history with documents they never actually opened.

## Root cause

_not recorded_

## Fix

Adds a `skipHistory` option to the create document endpoint to prevent automatic `viewed_at` records from being created when documents are inserted programmatically.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
