---
pr: 1350
title: "fix(email-service): Attachment upload race condition"
date: 2026-02-05
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/fixtures/upload_claim_tests.sql"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload.rs"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/upload/test.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260204000000_add_document_upload_claimed_at.sql"
severity: user-facing
source: backfilled
---

# fix(email-service): Attachment upload race condition

[#1350](https://github.com/macro-inc/macro/pull/1350), merged 2026-02-05.

## Symptom

When multiple pubsub messages arrive for the same email thread in quick succession, concurrent workers would both call `new_email_document_atts` / `new_email_media_atts` and see the same attachments as needing upload. The `document_email` row that marks an attachment as uploaded is only inserted after the upload completes, creating a window where both workers upload the same file.

## Root cause

_not recorded_

## Fix

- Fixes a race condition where multiple pubsub workers could upload the same email attachment simultaneously
- Adds atomic claim mechanism using PostgreSQL CTE to prevent duplicate uploads
- Adds `upload_claimed_at` column to `email_attachments` table to track claimed attachments

## How it was found

_not recorded_

## Prevention

- Added `upload_claim_tests.sql` fixture with test scenarios
- Added tests verifying attachments are claimed on first call
- Added tests verifying second call returns empty results
- Added tests verifying pre-claimed attachments are excluded

## Prior art

_not recorded_
