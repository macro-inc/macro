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
source: backfilled
---

# fix(email): time out mailbox writes that wait on a row lock

[#11492](https://github.com/macro-inc/macro/pull/11492), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A Gmail sync stall showed what happens when a mailbox write waits on a row lock with no limit. One team's CRM contact population held a share lock on a mailbox's `email_links` row for its whole transaction. Gmail history commits queued behind it, each one holding a pooled connection, until the email workers ran out and sync failed for every mailbox. #11471 gave that one commit a 5 s `lock_timeout`. Every other mailbox transaction in `mailbox_pg` still waits indefinitely, and most of them lock the link row too. Two pooled reads also lock it: the settings access check and the lifecycle snapshot each run an autocommit `FOR UPDATE`.

Inbox sync failures also hid a lock timeout like that one. `prefix_error_source` rebuilt each error as `anyhow!("{op}: {source}")`, so only the outermost message survived. The SQLSTATE never reached the logs or the spans.

## Fix

`PgMailboxSync::begin` opens a transaction and runs `SET LOCAL lock_timeout = '5s'`. Every `mailbox_pg` transaction goes through it, so a write that cannot get its locks fails with SQLSTATE 55P03 instead of holding a connection. Each caller then retries that error rather than treating it as permanent.

- **Per transaction, not a pool default.** The email service's pool is shared with the CRM population, the backfill outbox and the other workers, which keep their current behaviour.
- **One value for every caller.** User requests also get 5 s. A longer wait would not help a disconnect: Postgres keeps granting new share locks while a writer waits, so a disconnect queued behind share lockers can wait out any timeout. The user gets a retryable answer instead of a hung request.
- **In-place retries are bounded.** They cover only what a later attempt cannot recover: writes that record a provider call's result (draft checkpoints, a command's draft write version), and link deletions the queue would dead-letter. Each attempt opens its own transaction, so no connection is held between attempts, and all the attempts fit inside the lease or the queue's visibility timeout.
- **The tradeoff of retrying in place.** The draft, command and link-manager workers each run one unit at a time, so a contended unit holds its worker for up to about 80 s (drafts, commands) or 160 s (link manager) before it gives up. The lock wait it replaces held the worker without any limit. These are timed retries rather than a wait on a signal, because the lock belongs to another process and Postgres sends no wakeup when it is released.
- **Reads that don't need the lock skip it.** The settings access pre-check runs again under the lock inside every write, so it reads without the lock. That lets the blocked-sender and pending-operation reads answer while a CRM population holds the link. Credential health is recorded on every Outlook token fetch and is nearly always unchanged; it is now read without the lock, and only a change locks and writes. Otherwise every Graph call for a share-locked mailbox would fail after 5 s, including the submit of a send that has already started.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rules/ast-grep-tests/email-mailbox-transactions-time-out-locks-test.yml`

## Prior art

_not recorded_
