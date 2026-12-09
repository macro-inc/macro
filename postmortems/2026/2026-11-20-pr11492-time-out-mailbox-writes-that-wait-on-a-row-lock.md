---
pr: 11492
title: "fix(email): time out mailbox writes that wait on a row lock"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_service"
paths:
  - ".sqlx/query-64e8e13da3f31c2cc714fc94732f4e8219d2a61057950b0076f391ae5be1be90.json"
  - ".sqlx/query-a9dc8ebf6e9c88abbcbc1e4725f5b9be0daef25f7d37e399310d7722fdd3f472.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/commands.rs"
  - "crates/email/src/domain/mailbox/commands/test.rs"
  - "crates/email/src/domain/mailbox/drafts.rs"
  - "crates/email/src/domain/mailbox/drafts/test.rs"
  - "crates/email/src/domain/mailbox/inbox_sync.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/admission.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/deletion.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/events.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/history.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/labels.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/upsert_message/contacts.rs"
  - "crates/email/src/domain/mailbox/lifecycle.rs"
  - "crates/email/src/domain/mailbox/link_manager.rs"
  - "crates/email/src/domain/mailbox/link_manager/test.rs"
  - "crates/email/src/domain/mailbox/link_manager/test/fakes.rs"
  - "crates/email/src/domain/message_labels/gmail_ops.rs"
  - "crates/email/src/domain/message_labels/gmail_ops/test.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/commands.rs"
  - "crates/email/src/outbound/mailbox_pg/commands/test.rs"
  - "crates/email/src/outbound/mailbox_pg/contacts.rs"
  - "crates/email/src/outbound/mailbox_pg/credentials.rs"
  - "crates/email/src/outbound/mailbox_pg/credentials/test.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test.rs"
  - "crates/email/src/outbound/mailbox_pg/drafts/test/lock_timeouts.rs"
  - "crates/email/src/outbound/mailbox_pg/gmail_history.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle.rs"
  - "crates/email/src/outbound/mailbox_pg/lifecycle/test.rs"
  - "crates/email/src/outbound/mailbox_pg/reimport.rs"
  - "crates/email/src/outbound/mailbox_pg/settings.rs"
  - "crates/email/src/outbound/mailbox_pg/settings/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/lock_timeouts.rs"
  - "crates/email/src/outbound/mailbox_pg/watches.rs"
  - "crates/email/src/outbound/mailbox_pg/watches/test.rs"
  - "docs/development/style-guide.md"
  - "rules/ast-grep-tests/__snapshots__/email-mailbox-transactions-time-out-locks-snapshot.yml"
  - "rules/ast-grep-tests/email-mailbox-transactions-time-out-locks-test.yml"
  - "rules/ast-grep/email-mailbox-transactions-time-out-locks.yml"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/api/email/labels.rs"
  - "services/email_service/src/api/email/links/access.rs"
  - "services/email_service/src/pubsub/gmail_ops/error_handlers.rs"
  - "services/email_service/src/pubsub/inbox_sync/error_handlers.rs"
  - "services/email_service/src/pubsub/inbox_sync/error_handlers/test.rs"
  - "services/email_service/src/pubsub/util.rs"
severity: user-facing
source: enriched
---

# fix(email): time out mailbox writes that wait on a row lock

[#11492](https://github.com/macro-inc/macro/pull/11492), merged 2026-11-20.

## Symptom

Gmail sync stalled across mailboxes after a long-running transaction held a mailbox row lock and waiting writes occupied the worker connection pool.

## Root cause

Most `mailbox_pg` transactions had no lock timeout. Some pooled reads also took row locks, and inbox sync error wrapping could lose the deeper cause.

## Fix

Use a shared transaction begin path with a five-second lock timeout for mailbox writes and locking reads. Remove locks from checks that the write repeats and preserve the error chain so contention is identifiable and retryable.

## How it was found

The PR body ties the Gmail sync stall to a CRM transaction's share lock and pooled connections waiting behind it.

## Prevention

Update the mailbox command tests for contention and retry behavior.

## Prior art

- [#11471](https://github.com/macro-inc/macro/pull/11471): added the lock timeout to the Gmail history commit affected by the incident.
