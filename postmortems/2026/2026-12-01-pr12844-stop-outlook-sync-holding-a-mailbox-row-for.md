---
pr: 12844
title: "fix(email): stop Outlook sync holding a mailbox row for minutes"
date: 2026-12-01
area: "email"
crates:
  - "email"
paths:
  - ".sqlx/query-00b1e2aaf2be5c924aa7fcd54515503be229aad3b1b571f45e0a6a58e6b859ff.json"
  - ".sqlx/query-0b68cf0cefe0db6d9d838da3cc0965a640239828bce6247fb1dd4da376916987.json"
  - ".sqlx/query-0b7d6e01be005b7456de49f2917a5449a93525fc3ebd0adf6bfe5e3be5b2526d.json"
  - ".sqlx/query-5e24ec0ca09e89e6a2bbff1cac5037ed5d5cd1806b5fb161048c3d803d235164.json"
  - ".sqlx/query-67cab79de3e55c1adbd9536da18d79575e5853123abc66053c3e5f952e75e565.json"
  - ".sqlx/query-91d7badfc9cd004327cba280d60690632c8f3c4c802f2b8b385c72413b55e210.json"
  - ".sqlx/query-b7d6442e06e16df8ffb2fffd6f8d736b49e5677930282a1f8113a0b4b59131d0.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/test.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/catalog.rs"
  - "crates/email/src/outbound/mailbox_pg/settle.rs"
  - "crates/email/src/outbound/mailbox_pg/settle/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop Outlook sync holding a mailbox row for minutes

[#12844](https://github.com/macro-inc/macro/pull/12844), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Microsoft's new-mail notifications for some Outlook mailboxes failed with a lock timeout: the webhook waits at most 5 s for the mailbox's `email_links` row, and that row was held for minutes at a time. The holder was the Outlook sync itself.

`maintain_lease` renewed a unit's lease every 30 s by pausing the unit until the renewal finished. A message's renewal updates its `email_message_reconciliation` row, which the message's open transaction (ingest, then completion) holds. A renewal that came due inside that transaction waited on it, the transaction waited to be polled, and it sat idle with the mailbox row locked until the database's 5-minute `idle_in_transaction_session_timeout` killed it. The database log shows the pattern: a renewal waiting 350 s, ended by "terminating connection due to idle-in-transaction timeout" on the holder, the same second every waiter on that mailbox row (webhooks, sync writes, Outlook calendar sync) got through.

Large imports hit it every time. The last import row's completion (`settle_import`) queued the whole mailbox's attachment rechecks and counted its messages inside the link-locked transaction: 30 s to over 3 minutes on a mailbox with ~150k messages, so it always crossed a renewal. The completion rolled back, the import never completed, and each retry held the mailbox again for about 6.5 minutes.

## Fix

```
before                                   after
------                                   -----
read + ingest + complete                 read + ingest        renewal (beside)
   │ (lease renewed by pausing the work)    │ polled while a renewal waits
   ▼                                        ▼
complete_message tx (link locked)        complete_message tx (link locked)
   settle: decide + recheck INSERT          settle: decide only
           + count messages                 commit
   commit                                ─ finish_settle (no link lock) ─
                                            recheck: one worker, advisory lock,
                                                     checks it is still due
                                            count messages for the completion log
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
