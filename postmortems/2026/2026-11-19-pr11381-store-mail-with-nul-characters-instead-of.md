---
pr: 11381
title: "fix(email): store mail with NUL characters instead of retrying it"
date: 2026-11-19
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/ingest.rs"
  - "crates/email/src/outbound/mailbox_pg/progress/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/retries.rs"
  - "crates/email/src/outbound/mailbox_pg/test/unstorable_values.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/parse/mod.rs"
  - "crates/email_db_client/src/parse/nul_characters.rs"
  - "crates/email_db_client/src/parse/service_to_db.rs"
  - "crates/email_db_client/src/threads/insert/test.rs"
  - "docs/runbooks/outlook-sync.md"
  - "services/email_service/src/outbound/mailbox_projection.rs"
severity: user-facing
source: backfilled
---

# fix(email): store mail with NUL characters instead of retrying it

[#11381](https://github.com/macro-inc/macro/pull/11381), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

PostgreSQL `text` and `varchar` values cannot hold U+0000, and `jsonb` strings cannot either. Mail sometimes carries one in a subject, body, display name or header, and neither provider path removed it, so such a message failed its `email_messages` insert with SQLSTATE 22021 (`invalid byte sequence for encoding "UTF8": 0x00`) on every attempt:

- Outlook sync mapped every database error to "mailbox persistence is unavailable", deferred the message for up to 30 minutes at a time as if the database were down, and abandoned it after 50 attempts, about a day later. Until then the folder's import round could not complete. In production one mailbox's first import has been deferring a batch of messages this way, and another mailbox has had messages abandoned with this error.
- Gmail's backfill skipped the message (its savepoint treats class 22 as unstorable), and Gmail's live sync retried it until the queue gave up. Either way the message never reached the user.

## Fix

Two independent changes:

1. **Remove NUL characters where provider data meets the database.** `email_db_client::parse::service_to_db` is the mapping every provider insert path goes through, and it already clamps values to their `varchar` widths (`column_limits`) for the same reason. It now also removes NUL characters (`parse::nul_characters`) from message text and headers, contact names and attachment metadata. Mail clients render a NUL as nothing, so the stored text reads as the user would see it in Outlook or Gmail.
2. **Stop retrying data the database refuses as an outage.** Outlook sync's database errors now go through `MailboxError::database`, which reports a SQLSTATE the Gmail backfill already treats as unstorable (`is_unstorable_sqlstate`: class 22, NOT NULL and CHECK violations) as the new `MailboxError::Unstorable` (`defer_reason=unstorable`) instead of `Database` (`persistence`). A message reconciliation retries it the way it retries a refusal Graph won't change: 3 tries, 10 minutes apart, then abandoned. The tries let a refusal that briefly hit valid data (a deploy in progress) clear without losing the message. As with every abandoned message, the next provider change, a resync or a reconnect queues it again with fresh attempts, and the folder's import round can complete in the meantime, about 20 minutes after the first failure instead of a day.

```
provider message ──► service_to_db (clamp widths, remove NUL) ──► INSERT
                                                                   │ refused (class 22, 23502, 23514)
                                                                   ▼
                                       Outlook: Unstorable ─► 3 tries, 10 min apart (was: ~1 day as an outage)
                                       Gmail backfill:     ─► skipped, rest of thread written (unchanged)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
