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
source: enriched
---

# fix(email-service): Get attachment document_id endpoint upload location

[#584](https://github.com/macro-inc/macro/pull/584), merged 2025-12-12.

## Symptom

The email frontend requested image and video attachments through `GET /attachment/document_id`, which expected an attachment in document storage. On-demand media uploads went to file storage.

## Root cause

`upload_attachment` in `util/upload_attachment.rs` chose its backend solely from the MIME type. The document-ID handler had no way to request document storage for an image or video.

## Fix

`AttachmentUploadArgs` now carries an explicit `AttachmentUploadDestination`, and `upload_attachment` dispatches on it. The handler in `get_document_id.rs` always requests `Dss`. Backfill and webhook uploads still select `Sfs` for image and video MIME types and `Dss` for other attachments.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#483](https://github.com/macro-inc/macro/pull/483): Earlier fix for email attachment upload endpoint behavior that also touched the shared upload paths.
