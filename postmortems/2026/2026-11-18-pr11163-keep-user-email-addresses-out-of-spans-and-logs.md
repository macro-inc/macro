---
pr: 11163
title: "fix(email): keep user email addresses out of spans and logs"
date: 2026-11-18
area: "email"
crates:
  - "email"
  - "email_service"
  - "models_email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/backfill_jobs/worker/attachment.rs"
  - "crates/email/src/domain/backfill_jobs/worker/followups.rs"
  - "crates/email/src/domain/backfill_jobs/worker/seed.rs"
  - "crates/email/src/domain/mailbox/connection/gmail.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/upsert_message/notifications.rs"
  - "crates/email/src/domain/models/preview.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/previews.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/inbound/attachment.rs"
  - "crates/email/src/inbound/axum/previews_router.rs"
  - "crates/email/src/inbound/toolset/get_thread.rs"
  - "crates/email/src/inbound/toolset/list_inboxes.rs"
  - "crates/email/src/inbound/toolset/list_labels.rs"
  - "crates/email/src/inbound/toolset/send_confirmed_email.rs"
  - "crates/email/src/inbound/toolset/send_email.rs"
  - "crates/email/src/inbound/toolset/set_sender_policy.rs"
  - "crates/email/src/inbound/toolset/update_thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo/contact.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/email_pg_repo/preview.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/user_label.rs"
  - "crates/email/src/outbound/email_pg_repo/test/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email/src/outbound/focus_pg.rs"
  - "crates/email/src/telemetry_capture.rs"
  - "crates/models_email/src/gmail/gmail_ops.rs"
  - "crates/models_email/src/gmail/gmail_ops/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/backfill/cancel.rs"
  - "services/email_service/src/api/email/backfill/get.rs"
  - "services/email_service/src/api/email/contacts/list.rs"
  - "services/email_service/src/api/email/drafts/scheduled/upsert.rs"
  - "services/email_service/src/api/email/init.rs"
  - "services/email_service/src/api/email/labels/create.rs"
  - "services/email_service/src/api/email/labels/delete.rs"
  - "services/email_service/src/api/email/links/calendar.rs"
  - "services/email_service/src/api/email/links/delete.rs"
  - "services/email_service/src/api/email/links/health_check.rs"
  - "services/email_service/src/api/email/links/list.rs"
  - "services/email_service/src/api/email/links/resync.rs"
  - "services/email_service/src/api/email/messages/get.rs"
  - "services/email_service/src/api/email/messages/labels.rs"
  - "services/email_service/src/api/email/sync/disable.rs"
  - "services/email_service/src/api/email/threads/archived.rs"
  - "services/email_service/src/api/email/threads/get.rs"
  - "services/email_service/src/bin/backfill_gmail_attachments/upload.rs"
  - "services/email_service/src/bin/backfill_sfs_attachments/upload.rs"
  - "services/email_service/src/outbound/inbox_connection.rs"
  - "services/email_service/src/util/sync_contacts.rs"
  - "services/email_service/src/util/upload_attachment.rs"
  - "services/email_service/src/utils.rs"
severity: user-facing
source: enriched
---

# fix(email): keep user email addresses out of spans and logs

[#11163](https://github.com/macro-inc/macro/pull/11163), merged 2026-11-18.

## Symptom

Email service traces and logs could contain user and sender addresses, subjects, and attachment metadata.

## Root cause

`MacroUserIdStr` exposed the address through Debug and Display. Email tracing recorded those arguments and other request values automatically, and sender-operation payloads printed addresses when debug-formatted.

## Fix

The email crate and service skip identifying and message-content arguments and record opaque IDs when available. Attachment uploads trace an attachment ID, and block and unblock payloads redact the address in Debug output.

## How it was found

A tracing audit found the same address capture pattern across email paths.

## Prevention

The diff updates `crates/email/src/outbound/email_pg_repo/test/draft.rs` and `crates/models_email/src/gmail/gmail_ops/test.rs`.

## Prior art

None found.
