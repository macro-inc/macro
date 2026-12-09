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
source: enriched
---

# fix(email-service): email upload attachment endpoint issues

[#483](https://github.com/macro-inc/macro/pull/483), merged 2025-12-08.

## Symptom

Opening a previously uploaded email attachment could reuse a soft-deleted document. Newly created attachment documents could appear at the email's old position in Soup.

## Root cause

The attachment lookup in `email_db_client/src/attachments/provider/mod.rs` ignored document deletion status, and `create_dss_document_record` always passed the email timestamp as `created_at`.

## Fix

The lookup joins `Document` and requires a null `deletedAt`, so a deleted attachment document can be uploaded again. In `email_service/src/util/upload_attachment.rs`, only backfill supplies the email timestamp, letting ordinary uploads use the current time.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
