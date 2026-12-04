---
pr: 9599
title: "fix(email): recover attachments whose upload never finished"
date: 2026-11-05
area: "email"
crates:
  - "documents"
  - "email"
  - "email_db_client"
paths:
  - ".sqlx/query-1b81042c78e1ed0307bcea8735f699c3e4908ae7533f74144f27a5bcd0c4e5f6.json"
  - ".sqlx/query-b3bb26f4b163d8bea13a5a3fb0ea3d89543ceaefae74f8962e4504196d0b76c2.json"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/domain/service/tests.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests.rs"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/attachment_access.rs"
  - "crates/email/src/domain/attachment_access/test.rs"
  - "crates/email/src/outbound/email_pg_repo/attachment_access.rs"
  - "crates/email_db_client/fixtures/get_document_by_att_id.sql"
  - "crates/email_db_client/src/attachments/provider.rs"
  - "crates/email_db_client/src/attachments/provider/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): recover attachments whose upload never finished

[#9599](https://github.com/macro-inc/macro/pull/9599), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Opening an email attachment could fail with "Document location is not ready as a presigned URL" and never recover, even after a reload. Now, opening it from the email uploads the file again.

An import links an attachment to its document before the bytes reach storage. If the upload or its finalization fails, the document stays pending, and every later path treats the attachment as done:

- `AttachmentReadService::document` returns the linked document without checking it.
- Sync stops offering the attachment, because the link exists.
- A repeat import gets `presigned_url: None`, so it has nowhere to upload.

Task: MACRO-4750

## Fix

```
open attachment from an email
  linked document awaiting its upload?
    no  -> open it
    yes -> read the bytes from the provider
           DSS import reuses the document
             pending and checksum matches -> new upload URL -> PUT -> finalizer marks it ready
           any failure -> log it and open the document anyway
```

Uploading again is safe if the first upload is still running: the bytes are identical and the finalizer does nothing once a document is ready.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/domain/service/tests.rs`
- `crates/documents/src/outbound/pg_document_repo/tests.rs`

## Prior art

_not recorded_
