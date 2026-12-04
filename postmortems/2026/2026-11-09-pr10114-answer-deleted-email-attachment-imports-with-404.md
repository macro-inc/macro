---
pr: 10114
title: "fix(documents): answer deleted email attachment imports with 404"
date: 2026-11-09
area: "documents"
crates:
  - "document_storage_service_client"
  - "documents"
  - "email_service"
  - "model"
paths:
  - "crates/document_storage_service_client/src/document.rs"
  - "crates/document_storage_service_client/src/document/test.rs"
  - "crates/documents/src/domain/models.rs"
  - "crates/documents/src/domain/service.rs"
  - "crates/documents/src/inbound/axum_router.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/documents/src/outbound/pg_document_repo.rs"
  - "crates/documents/src/outbound/pg_document_repo/create.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests.rs"
  - "crates/documents/src/outbound/pg_document_repo/tests/email_import_deleted.rs"
  - "crates/model/src/document/response.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/outbound/attachment_access.rs"
  - "services/email_service/src/outbound/mailbox_projection.rs"
  - "services/email_service/src/pubsub/backfill/backfill_attachment.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message.rs"
  - "services/email_service/src/pubsub/inbox_sync/operations/upsert_message/test.rs"
  - "services/email_service/src/util/upload_attachment.rs"
severity: user-facing
source: backfilled
---

# fix(documents): answer deleted email attachment imports with 404

[#10114](https://github.com/macro-inc/macro/pull/10114), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

cloud-storage-service raised target-group 5xx alerts on `POST /internal/documents`, the route the email worker uses to import attachments. Each 500 was `insert or update on table "document_email" violates foreign key constraint "document_email_email_attachment_id_fkey"`. Logs show 3–68 a day back to the start of log retention (early October), so this is not a recent regression.

The attachment row was deleted between the worker claiming it and DSS linking it. Every sampled failing trace is an `upsert_message` for a Gmail draft (`is_draft`, `DRAFT` label). When a draft is saved again, Gmail gives it a new message id; inbox sync then deletes the old revision, and `email_attachments` and `document_email` cascade. A client that re-saves a draft every few seconds makes this frequent. In the alerting trace, the worker claimed 17 attachments of one draft and uploaded them one after another. The first uploads linked, then the revision was deleted, and the last four imports hit the foreign key within 300 ms.

The worker already skipped the failure with no retry, and the DSS transaction rolled back, so no data was lost or orphaned. The deleted rows are not valid work: the newer revision brings its own attachment rows, which import and reuse the document by content SHA. The fix is to stop treating this expected outcome as a server error.

Inserts commit before anything is claimed, because the claim query reads committed rows. That rules out a race with the attachment insert.

## Fix

```
worker claims attachment ──► POST /internal/documents ──► link document_email
                                                            │
                         attachment row deleted meanwhile ──┤ FK violation
                                                            ▼
            before: 500, ERROR logs          after: rollback, 404 {code: EMAIL_ATTACHMENT_NOT_FOUND}
                                                            ▼
                         worker: AttachmentDeleted ─► skip at INFO, no retry, no claim to release
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/documents/src/inbound/axum_router/tests.rs`
- `crates/documents/src/outbound/pg_document_repo/tests.rs`
- `crates/documents/src/outbound/pg_document_repo/tests/email_import_deleted.rs`

## Prior art

_not recorded_
