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
source: enriched
---

# fix(email-service): Attachment upload race condition

[#1350](https://github.com/macro-inc/macro/pull/1350), merged 2026-02-05.

## Symptom

Concurrent inbox-sync Pub/Sub workers could upload the same attachment twice.

## Root cause

`new_email_document_atts` and `new_email_media_atts` could return the same pending attachment to two workers: they selected attachments not yet uploaded (no `document_email` row for documents, no `email_attachments_sfs` row for media), and those rows were written only after the upload finished.

## Fix

The `email_attachments` schema gains `upload_claimed_at`. `email_db_client/src/attachments/provider/upload.rs` claims the attachment and fetches its metadata in the same PostgreSQL statement so only the worker that claims it receives it.

## How it was found

_not recorded_

## Prevention

`new_email_document_atts_claims_attachments` and `new_email_media_atts_claims_attachments` in `email_db_client/src/attachments/provider/upload/test.rs` cover first claims and repeat calls, and the `*_excludes_preclaimed_attachments` tests cover rows already claimed, using `email_db_client/fixtures/upload_claim_tests.sql`.

## Prior art

None found.
