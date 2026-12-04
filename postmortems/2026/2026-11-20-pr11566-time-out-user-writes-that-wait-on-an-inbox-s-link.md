---
pr: 11566
title: "fix(email): time out user writes that wait on an inbox's link lock"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_service"
  - "graphql_email"
  - "web"
paths:
  - ".sqlx/query-054de1b87e14fc6c3329485802abfccbe166b5828d9943c183b96eeee95edb61.json"
  - ".sqlx/query-1ad3aad88cc6c55845746876530558b5509e48d571b8e19239dd38c84116b8f5.json"
  - ".sqlx/query-239f9cabcfb30f70239edb282378f9581bf8a810826cf4704ca117e3ee8e23a6.json"
  - ".sqlx/query-43ea1890c1ca355f8fdc249394d7b047188bc539326cdb6968a15c92685e9441.json"
  - ".sqlx/query-4da8f0942062a468af2a5d44655def9f32b932cb46db256018b1bde7c9613643.json"
  - ".sqlx/query-5186309ba9f2882f8fc4205e41fca48f99ee6011848a3c6896fedc66d45d51ef.json"
  - ".sqlx/query-59a778c347995087e6947a623a9e81620fa088e51f3159774e26fe3015aafaa9.json"
  - ".sqlx/query-7677f9dfcac015ebd246c47bd0e2d784dde28f972676382fe81730427bbeff3b.json"
  - ".sqlx/query-ae7e399adebcd2b441b2fa9e457f6c463b3a0aedbab8b98ea90dda7989666af7.json"
  - ".sqlx/query-c73f9e0d4581d3ac983d10192df45eb6dd854a1c26d7a1e8408b642064332463.json"
  - ".sqlx/query-c8df8acd09ba61f8c5bc46a9dde704641b1853420b5d4e3e57a9d445484462b7.json"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.ts"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/draft_attachments.rs"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/commands/test.rs"
  - "crates/email/src/domain/mailbox/drafts/test.rs"
  - "crates/email/src/domain/mailbox/projection/test.rs"
  - "crates/email/src/domain/message_labels.rs"
  - "crates/email/src/domain/message_labels/test.rs"
  - "crates/email/src/domain/models/error.rs"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service.rs"
  - "crates/email/src/domain/service/draft.rs"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/inbound/axum/draft_router.rs"
  - "crates/email/src/inbound/axum/send_router.rs"
  - "crates/email/src/inbound/axum/send_router/test.rs"
  - "crates/email/src/inbound/axum/thread_labels_router.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_attachments.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_attachments/test.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_resolution.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer.rs"
  - "crates/email/src/outbound/email_pg_repo/draft_transfer/test.rs"
  - "crates/email/src/outbound/email_pg_repo/mailbox_action.rs"
  - "crates/email/src/outbound/email_pg_repo/message.rs"
  - "crates/email/src/outbound/email_pg_repo/scheduled.rs"
  - "crates/email/src/outbound/email_pg_repo/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/sender_policy.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send_attempt/lock_timeouts.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email/src/outbound/mailbox_pg/commands/test.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test/lock_timeouts.rs"
  - "crates/graphql_email/src/mutation.rs"
  - "crates/graphql_email/src/mutation/test.rs"
  - "docs/development/style-guide.md"
  - "rules/ast-grep-tests/__snapshots__/email-link-lock-transactions-time-out-snapshot.yml"
  - "rules/ast-grep-tests/__snapshots__/email-mailbox-transactions-time-out-locks-snapshot.yml"
  - "rules/ast-grep-tests/__snapshots__/ts-no-solid-lazy-snapshot.yml"
  - "rules/ast-grep-tests/__snapshots__/tsx-no-solid-lazy-snapshot.yml"
  - "rules/ast-grep-tests/email-link-lock-transactions-time-out-test.yml"
  - "rules/ast-grep/email-link-lock-transactions-time-out.yml"
  - "services/email_service/src/api/email/drafts/attachment_error.rs"
  - "services/email_service/src/api/email/drafts/attachment_error/test.rs"
  - "services/email_service/src/api/email/drafts/delete.rs"
  - "services/email_service/src/api/email/drafts/scheduled/upsert.rs"
  - "services/email_service/src/api/email/messages/labels.rs"
  - "services/email_service/src/api/email/messages/labels/test.rs"
  - "services/email_service/src/api/email/threads/archived.rs"
  - "services/email_service/src/api/email/threads/seen.rs"
  - "services/email_service/src/outbound/message_labels.rs"
severity: user-facing
source: backfilled
---

# fix(email): time out user writes that wait on an inbox's link lock

[#11566](https://github.com/macro-inc/macro/pull/11566), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

#11492 gave every `mailbox_pg` transaction a 5 s `lock_timeout`. The user-facing writes in `email_pg_repo` still lock the inbox's `email_links` row with no limit: draft saves, sends, attachments, discards, conflict resolution, transfers between inboxes, schedules, Undo send, mailbox actions and sender blocks. A CRM contact population share-locks that row for its whole transaction, and a consent backfill runs several back to back. Each of these requests conflicted with that share lock, so it hung while holding a pooled connection. Enough of them would run the email service's pool dry for every user.

## Fix

- **A bounded wait.** `email_pg_repo::begin` opens a transaction and runs `SET LOCAL lock_timeout = '5s'`, as `PgMailboxSync::begin` does. All 11 transactions that lock the link row use it. The limit also covers their advisory locks.
- **A share lock where exclusion isn't needed.** The link lock in draft save, send admission, attachments, discard, resolution, transfer, scheduling and Undo send only fences the inbox's lifecycle and keeps the workers' link-then-message lock order. These now take `FOR SHARE`, which still waits for the mailbox workers and a disconnect (they lock the row exclusively) but no longer conflicts with a CRM population. User writes on one draft still serialize on its message row and on the draft-client, attempt and transfer advisory locks, which is all Gmail's saves, discards, schedules and Undo sends ever relied on. Per site, below.
- **Two sites keep the exclusive lock.** A mailbox action's `accepted_order` is allocated under it, and the command claim runs commands with overlapping targets in that order. A share lock would let a later archive or unarchive run first. Sender policy keeps it to match the settings worker. Both now give up after 5 s behind a CRM population instead of waiting it out.
- **A retryable error.** A lock timeout is `EmailErr::Contended` ("inbox is busy; retry the operation"), the same message as the lifecycle routes' `Contended` from #11492. The transaction rolls back, so the request is safe to repeat. `email_pg_repo` is built without the `mailbox` feature, so it checks the SQLSTATE itself (`is_lock_timeout`). The constant `LOCK_NOT_AVAILABLE` moved to the ungated `domain::models::error`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-storage/graphql-mutation-retry.test.ts`
- `rules/ast-grep-tests/email-link-lock-transactions-time-out-test.yml`

## Prior art

_not recorded_
