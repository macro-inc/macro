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
source: enriched
---

# fix(documents): answer deleted email attachment imports with 404

[#10114](https://github.com/macro-inc/macro/pull/10114), merged 2026-11-09.

## Symptom

Email attachment imports sometimes returned HTTP 500 from the internal document create route.

## Root cause

A draft could be replaced while the attachment worker was importing its old attachment. The row was deleted before `link_document_email`, causing an attachment foreign-key violation.

## Fix

The document create paths map that specific violation to a coded 404. The storage client exposes a typed deleted-attachment error, and the email worker handles it as a vanished attachment.

## How it was found

Target-group alerts and database errors exposed the failures. Sampled traces showed uploads for replaced drafts.

## Prevention

`crates/documents/src/outbound/pg_document_repo/tests/email_import_deleted.rs` covers disappearing rows. `crates/document_storage_service_client/src/document/test.rs` and the inbox worker tests cover typed error handling.

## Prior art

None found.
