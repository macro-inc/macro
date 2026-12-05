---
pr: 12542
title: "fix(email): don't notify for mail that arrives read or over a week old"
date: 2026-12-01
area: "email"
crates:
  - "docs"
  - "email"
paths:
  - "apps/docs/product/email.mdx"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/imports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/upsert_message/notifications.rs"
  - "crates/email/src/domain/mailbox/new_mail.rs"
  - "crates/email/src/domain/mailbox/new_mail/test.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/projection/test.rs"
severity: user-facing
source: enriched
---

# fix(email): don't notify for mail that arrives read or over a week old

[#12542](https://github.com/macro-inc/macro/pull/12542), merged 2026-12-01.

## Symptom

Imported or backfilled mail could trigger hundreds of new-mail notifications for old or already read messages.

## Root cause

The notification paths treated a message newly stored in the database as new mail without checking read state or age.

## Fix

`mailbox/new_mail.rs` adds a shared rule for unread mail at most seven days old. Gmail upsert notifications and Outlook projection call it before notifying.

## How it was found

Production notification samples showed floods during provider imports and initial sync.

## Prevention

`new_mail/test.rs`, `projection/test.rs`, and `inbox_sync/test/imports.rs` cover the notification filter.

## Prior art

None found.
