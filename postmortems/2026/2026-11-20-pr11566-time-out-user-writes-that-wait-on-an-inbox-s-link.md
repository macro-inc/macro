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
source: enriched
---

# fix(email): time out user writes that wait on an inbox's link lock

[#11566](https://github.com/macro-inc/macro/pull/11566), merged 2026-11-20.

## Symptom

An interactive email write could hang behind mailbox or CRM population locks and occupy a pooled connection.

## Root cause

`email_pg_repo` transactions had no lock timeout and took exclusive link locks even for operations that only needed a lifecycle fence.

## Fix

`email_pg_repo::begin` sets a five-second transaction lock timeout. Writes that only need lifecycle fencing use `FOR SHARE`, while lower-level locks continue to serialize conflicting draft work.

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/send_attempt/lock_timeouts.rs`, the draft transfer and attachment tests, and `rules/ast-grep-tests/email-link-lock-transactions-time-out-test.yml` cover lock behavior and the transaction invariant.

## Prior art

- [#11492](https://github.com/macro-inc/macro/pull/11492): Added bounded lock waits to the mailbox worker transactions.
