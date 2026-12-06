---
pr: 609
title: "fix(email-service) Handle null attachment filename during upload"
date: 2025-12-15
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-b3cccb591b27205ca6ed2b1575606e62d2f22b14691b9c428438b9452cae83da.json"
  - "rust/cloud-storage/email_db_client/fixtures/fetch_insertable_attachments_for_new_email.sql"
  - "rust/cloud-storage/email_db_client/fixtures/fetch_thread_attachments_for_backfill.sql"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload.rs"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload/test.rs"
  - "rust/cloud-storage/email_service/src/bin/backfill_gmail_attachments/process.rs"
  - "rust/cloud-storage/email_service/src/bin/backfill_gmail_attachments/upload.rs"
  - "rust/cloud-storage/email_service/src/util/upload_attachment.rs"
  - "rust/cloud-storage/models_email/src/email/service/attachment.rs"
severity: user-facing
source: enriched
---

# fix(email-service) Handle null attachment filename during upload

[#609](https://github.com/macro-inc/macro/pull/609), merged 2025-12-15.

## Symptom

Email attachment uploads could fail when an attachment had a null filename.

## Root cause

 `fetch_attachment_upload_metadata_by_id` decoded the filename as required, and the document upload path needed a name for the non-null `Document.name` field.

## Fix

 `attachments/provider/upload.rs` reads upload metadata with an optional filename and excludes nameless attachments from document selection queries. The upload flow returns an error when a document attachment has no name and allows nameless static media uploads.

## How it was found

_not recorded_

## Prevention

Fixtures `fetch_insertable_attachments_for_new_email.sql` and `fetch_thread_attachments_for_backfill.sql` add nameless PDF rows. The selection tests in `rust/cloud-storage/email_db_client/src/attachments/provider/upload/test.rs` verify that eligible named attachments are still selected.

## Prior art

None found.
