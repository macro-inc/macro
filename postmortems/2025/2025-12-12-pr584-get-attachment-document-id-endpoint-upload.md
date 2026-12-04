---
pr: 584
title: "fix(email-service): Get attachment document_id endpoint upload location"
date: 2025-12-12
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/attachments/get_document_id.rs"
  - "rust/cloud-storage/email_service/src/pubsub/backfill/increment_counters.rs"
  - "rust/cloud-storage/email_service/src/pubsub/webhook/operations/upsert_message.rs"
  - "rust/cloud-storage/email_service/src/util/upload_attachment.rs"
  - "rust/cloud-storage/models_email/src/email/service/attachment.rs"
severity: user-facing
source: backfilled
---

# fix(email-service): Get attachment document_id endpoint upload location

[#584](https://github.com/macro-inc/macro/pull/584), merged 2025-12-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Soon, the FE will display image/video email attachments using SFS. However, until the change is made, it grabs image/video attachments using the `GET /attachment/document_id` endpoint, which expects the attachment it is querying for to be stored in DSS.

Reverting the logic in that endpoint to always upload the requested attachment to DSS, instead of uploading requested image attachments to SFS.

Tested in dev successfully

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
