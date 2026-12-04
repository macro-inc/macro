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
source: backfilled
---

# fix(email): keep user email addresses out of spans and logs

[#11163](https://github.com/macro-inc/macro/pull/11163), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`MacroUserIdStr` prints the user's email address in both `Debug` and
`Display`, so any `#[tracing::instrument]` that records it, or any
`user_id = %…` field, sends that address to tracing. Draft save spans
recorded `macro_id` on every call. Sweeping `crates/email` and
`services/email_service` turned up the same pattern elsewhere, along with
spans that carried a subject, attachment metadata (filename, sender,
recipients) or a user's quoted send confirmation. The observability rule
forbids personal data in spans.

## Fix

- Draft save and delete spans skip `macro_id`; `link_id` stays recorded.
  These functions receive no opaque user id.
- Preview, thread label, focus, draft delete, mail projection and
  attachment spans skip their user id argument.
- AI email tool spans drop `user_id`, and `SendEmail` drops `subject`.
- email-service route spans drop `user_id` and keep the opaque
  `fusionauth_user_id`. The previews route drops `actor`, and the
  schedule route skips its request body.
- Attachment upload spans record `attachment_id` instead of the upload
  metadata.
- `BlockSenderPayload` and `UnblockSenderPayload` print no address in
  `Debug`, as `Link` already does. Without this, gmail ops failure spans
  and logs carried the blocked sender's address.
- Logs name the link or FusionAuth id instead of an address. Warnings for
  an address that fails to parse no longer include the parse error, which
  quotes the address.
- New tests read the draft spans back and check them for the caller's
  address, the recipient, the subject and the body, and check that the
  sender payloads' `Debug` prints no address.

Nothing in `infra/stacks/monitoring` or the tests reads the fields that
were removed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
