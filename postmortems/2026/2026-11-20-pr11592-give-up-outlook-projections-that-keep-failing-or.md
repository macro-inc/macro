---
pr: 11592
title: "fix(email): give up Outlook projections that keep failing or crashing"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "macro_db_client"
paths:
  - ".sqlx/query-1490ab77f220df0d206672d750d6b8b527fcde4236bf161a0f7e11232e190af4.json"
  - ".sqlx/query-d2bc6d8c591ca04b3752a82d27c13a05985cb7471e54a1b41f0d5d042fbafec5.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/projection.rs"
  - "crates/email/src/domain/mailbox/projection/test.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg/projection.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/projection_retries.rs"
  - "crates/macro_db_client/migrations/20261120082138_email_projection_outbox_unfinished_claims.down.sql"
  - "crates/macro_db_client/migrations/20261120082138_email_projection_outbox_unfinished_claims.up.sql"
  - "docs/runbooks/outlook-sync.md"
severity: user-facing
source: backfilled
---

# fix(email): give up Outlook projections that keep failing or crashing

[#11592](https://github.com/macro-inc/macro/pull/11592), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

The Outlook projection outbox (`email_projection_outbox`) applies a mailbox's synced changes to what the app shows: reindexing, view refreshes, notifications, CRM jobs, attachments. It never gave up on an entry. A recorded failure was retried every 30 s × attempts, capped at ten minutes, without limit. A worker that stopped mid-projection (killed for memory, a deploy) left its lease to expire, and the next claim ran the entry again without counting it, so an entry that kills its worker kept killing workers. Entries stuck this way spent a claim every round for days.

## Fix

Projection entries now stop the way message reconciliation does, using the same rules:

```
claim_projection
  lease still set from the last claim -> unfinished_claims + 1 (else 0)
  unfinished_claims >= 5 (UNFINISHED_CLAIM_LIMIT) -> give up unprojected

project fails -> message_retry(error, attempts)
  throttling, token, reauth             -> retry, claim given back (not counted)
  transient provider failure, lock wait -> retry, stops counting at 30 min backoff
  refusal Graph won't change, unstorable -> give up at 3
  anything else                          -> give up at 50 (about a day of backoff)

give up -> delete the entry, one "mailbox projection abandoned" WARN
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
