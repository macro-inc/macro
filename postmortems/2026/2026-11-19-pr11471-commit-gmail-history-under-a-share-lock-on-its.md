---
pr: 11471
title: "fix(email): commit Gmail history under a share lock on its link"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-1f84ee8c989f825dffe394a14dd27051c6e29d05d886bbd4d442dfe56e4b3dc6.json"
  - "crates/email/src/domain/mailbox/inbox_sync/test/history.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/src/outbound/mailbox_pg/gmail_history.rs"
  - "crates/email/src/outbound/mailbox_pg/gmail_history/test.rs"
severity: user-facing
source: enriched
---

# fix(email): commit Gmail history under a share lock on its link

[#11471](https://github.com/macro-inc/macro/pull/11471), merged 2026-11-19.

## Symptom

Gmail history commits could stall behind contact population work for the same mailbox.

## Root cause

The history transaction took an exclusive lock on the link even though it only wrote the history and outbox rows. That conflicted with the contact population transaction's share lock.

## Fix

In `mailbox_pg/gmail_history.rs`, the transaction takes a share lock on the link and retains an update lock on history. A lock timeout bounds waits behind link lifecycle changes.

## How it was found

_not recorded_

## Prevention

`mailbox_pg/gmail_history/test.rs` covers lock behavior, and `inbox_sync/test/history.rs` checks the history synchronization outcome.

## Prior art

None found.
