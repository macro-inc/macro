---
pr: 483
title: "fix(email-service): email upload attachment endpoint issues"
date: 2025-12-08
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-e46bb839438b0dc805a6336d9ab0e64bad441f07222bfe922c9da81c7d2c3a47.json"
  - "rust/cloud-storage/email_db_client/.sqlx/query-f253c2b856a3a264b27a08d68b36286344bdef6e504225847b094c87d7cdaa95.json"
  - "rust/cloud-storage/email_db_client/src/attachments/provider/mod.rs"
  - "rust/cloud-storage/email_service/src/api/email/attachments/get_document_id.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/backfill_attachment.rs"
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
  - "rust/cloud-storage/email_service/src/util/upload_attachment.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): email upload attachment endpoint issues

[#483](https://github.com/macro-inc/macro/pull/483), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Updating logic for uploading of email attachments to DSS. 

If a previously-uploaded attachment has been soft-deleted by the user, we should not serve that ID for the attachment anymore and should re-upload the attachment to DSS as if it never existed.

When uploading an attachment on-demand for a user (not during the backfill or inbox syncing process, but when they click on the attachment in the email block), we should set the `created_at`/`updated_at`/`viewed_at` for the document to `now()` so it shows up at the top of soup, instead of the timestamp of when the email was sent.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
