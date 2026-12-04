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

Concurrent email webhook workers could upload the same attachment twice.

## Root cause

`new_email_document_atts` and `new_email_media_atts` could return the same pending attachment to two workers because `document_email` recorded completion only after upload.

## Fix

The `email_attachments` schema gains `upload_claimed_at`. `email_db_client/src/attachments/provider/upload.rs` claims the attachment and fetches its metadata in the same PostgreSQL statement so only the worker that claims it receives it.

## How it was found

_not recorded_

## Prevention

`new_email_document_atts_claims_attachments` and `new_email_media_atts_claims_attachments` in `email_db_client/src/attachments/provider/upload/test.rs` cover first claims, repeat calls, and exclusion of pre-claimed attachments using `email_db_client/fixtures/upload_claim_tests.sql`.

## Prior art

None found.
