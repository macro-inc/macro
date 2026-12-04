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
source: backfilled
---

# fix(email): commit Gmail history under a share lock on its link

[#11471](https://github.com/macro-inc/macro/pull/11471), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Gmail history commits (`commit_history`) lock the mailbox's `email_links` row with `FOR UPDATE`. A CRM contact population for the same mailbox holds `FOR SHARE` on that row for its whole transaction, and a team's consent backfill keeps several populations running back to back. Postgres grants new share locks while a `FOR UPDATE` waits, so the history commits for that mailbox never got their lock. Each waiting commit held a pooled connection with no lock timeout, so they piled up until the email workers ran out of connections and sync stalled for every mailbox, not just the one being populated.

## Fix

`commit_history` writes only the history row and the lifecycle outbox, never `email_links`. It locks the link only so the link's lifecycle (sync active, not disconnecting) cannot change before it commits, and a share lock does that:

```
                         held by the other transaction
                  FOR SHARE (CRM population)   FOR UPDATE / UPDATE (disconnect)
before: FOR UPDATE OF l   waits, starves          waits, no timeout
after:  FOR SHARE OF l    proceeds                waits up to 5 s, then 55P03 -> redelivered
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
