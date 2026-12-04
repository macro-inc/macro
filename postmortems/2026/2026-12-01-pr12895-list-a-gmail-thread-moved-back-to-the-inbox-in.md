---
pr: 12895
title: "fix(email): list a Gmail thread moved back to the inbox in Inbox tabs"
date: 2026-12-01
area: "email"
crates:
  - "email"
  - "email_db_client"
paths:
  - ".sqlx/query-a2af7d24d1993fbdc8fc31149a376803fa1c00827bcb8f51c7d000c0a9adfa94.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/email_pg_repo/label.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "crates/email_db_client/src/threads/update.rs"
severity: user-facing
source: enriched
---

# fix(email): list a Gmail thread moved back to the inbox in Inbox tabs

[#12895](https://github.com/macro-inc/macro/pull/12895), merged 2026-12-01.

## Symptom

Moving a Gmail thread back to Inbox could leave it missing from the inbox list.

## Root cause

Provider sync had cleared the inbound sort timestamp, and the staged INBOX write restored visibility without recomputing that timestamp.

## Fix

The staged label path in `email_pg_repo/label.rs` calls `update_thread_metadata` when restoring a thread to Inbox. It then applies visibility as before.

## How it was found

_not recorded_

## Prevention

`email/src/outbound/email_pg_repo/test/thread_archive.rs` covers restoring a thread whose inbound timestamp was cleared.

## Prior art

- [#12801](https://github.com/macro-inc/macro/pull/12801): Updated the same Gmail inbox visibility and staged label paths.
