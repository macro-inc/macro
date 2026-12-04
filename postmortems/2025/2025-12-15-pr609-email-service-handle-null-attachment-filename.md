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
source: backfilled
---

# fix(email-service) Handle null attachment filename during upload

[#609](https://github.com/macro-inc/macro/pull/609), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

There is an edge case where the file name for an attachment can be null. Updating the attachment upload logic to handle this. We now return an error if the caller attempts to upload a DSS attachment with a null filename (`name` in `Document` table can't be null), whereas we upload image/video attachments with null filenames to SFS still (we don't care about the file name when uploading static media). The `null` edge case only appears to occur with image files anyway (how would you have a nameless pdf? not really possible)

Adding tests to validate the queries that fetch documents to upload to DSS don't return attachments with null filenames.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
