---
pr: 11573
title: "fix(email): abandon Outlook messages whose claims keep ending unfinished"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "macro_db_client"
paths:
  - ".sqlx/query-4fa84919197b460b31e6a74db9b427150b09caabaf6b80e35acaaad70e4043c1.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/macro_db_client/migrations/20261120051357_email_message_reconciliation_unfinished_claims.down.sql"
  - "crates/macro_db_client/migrations/20261120051357_email_message_reconciliation_unfinished_claims.up.sql"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: backfilled
---

# fix(email): abandon Outlook messages whose claims keep ending unfinished

[#11573](https://github.com/macro-inc/macro/pull/11573), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

When an Outlook message's read kills the worker reading it (the email workers' recent out-of-memory crash loop), the message is never given up on. `claim_message` adds an attempt and leases the row for 3 minutes. The worker dies, the lease expires, and the next worker claims the same row and dies the same way. The retry policy that abandons a message that keeps failing (`message_retry`) runs only on an outcome a worker records, and a crash records none. In that incident, 16 such rows each killed a worker every few minutes; one had been claimed 166 times over four days.

## Fix

Every recorded outcome either deletes the row (done) or clears its lease (any release). So a claim that finds the row still holding an expired lease follows a claim that never finished. Each claim also records the revision it reads, so a new change to the message starts the count over and is read.

```
claim ──► lease_id still set and same revision as the last claim?  yes ──► unfinished_claims + 1
                                                                  no  ──► unfinished_claims = 0
      ──► unfinished_claims >= 5 ──► abandon unread (existing abandoned state)
                              else ──► read and reconcile as before
```

The count is consecutive and per revision: the first claim after any recorded release, or of a newer revision, starts it over. A message abandoned this way waits at `available_at = 'infinity'` with attempts reset, like any abandoned message. A new change to it, a resync or a reconnect queues it again, and a revision that arrived during the lease is retried instead.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
