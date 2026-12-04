---
pr: 8912
title: "fix(email): cap concurrent backfill message writes across the fleet"
date: 2026-10-27
area: "email"
crates:
  - "email_service"
  - "models_email"
paths:
  - "crates/models_email/src/email/service/pubsub.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/pubsub/backfill/backfill_message.rs"
  - "services/email_service/src/pubsub/backfill/deferral.rs"
  - "services/email_service/src/pubsub/backfill/deferral/test.rs"
  - "services/email_service/src/pubsub/backfill/error_handlers.rs"
  - "services/email_service/src/pubsub/backfill/mod.rs"
  - "services/email_service/src/pubsub/backfill/write_slot.rs"
  - "services/email_service/src/util/redis.rs"
  - "services/email_service/src/util/redis/backfill_write_slots.rs"
  - "services/email_service/src/util/redis/backfill_write_slots/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): cap concurrent backfill message writes across the fleet

[#8912](https://github.com/macro-inc/macro/pull/8912), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Nothing limits how many backfill writes reach the primary at once. Each
email-service task runs 25 backfill workers, production runs 5 to 10 tasks, and
every Gmail message is written in its own transaction. The per-mailbox Gmail
gate limits Gmail calls, not database writes.

On 2026-10-27 that let one large backfill stall the production primary for about
an hour:

- **Volume:** backfill traffic on the queue ran at 2–3× its usual rate from
  06:00 UTC, and `email_messages` inserts ran at 140–219 rows/s against 35–113 on
  previous days.
- **Free space:** the bodies filled the free space in `email_messages`' TOAST
  table, which had been flat at 1,666 GB for days. From about 10:30 every new
  body had to grow the table.
- **Lock queue:** from 14:30 up to about 25 backfill inserts queued on that
  table's relation-extension lock. Postgres 14 grows a table one session at a
  time. Sessions waiting on `Lock:extend` went from none to 57 within a minute.
- **Impact:** CPU on the primary rose to 50–86%, and `cloud-storage-service` HTTP
  p95 reached 30 s, channel timelines included.

## Fix

A backfill message write now holds one of 20 slots shared by the whole fleet.
The slots are leases in one Redis sorted set (`email:backfill:write_slots`):

```
acquire (Lua, atomic):  drop expired leases
                        if fewer than 20 held → add lease (expires in 120 s), admit
                        else → refuse
caller:                 retry with jittered backoff (25 ms → 400 ms) for up to 10 s
                        admitted → insert_message → release (ZREM)
                        still refused → FailureReason::BackfillWritesBusy
                                      → deferred like a Gmail rate limit
```

- **Deferral:** a deferred operation goes back to the queue as a new delayed
  message (`deferral.rs`), so it keeps its 20 deliveries.
- **Visibility timeout:** the 10 s wait keeps a handler that also waited on the
  Gmail gate (up to 20 s) inside the queue's 60 s visibility timeout.
- **Crashes:** a dropped slot is released by a spawned task. A crashed worker's
  slot frees when its lease expires.
- **Redis failure:** if Redis can't decide, the write is deferred rather than
  made unmetered, the same fail-closed choice as the Gmail gate.
- **Live inbox sync:** it takes no slot.

- **Lease renewal:** a held slot renews its lease every 30 s for as long as its
  write runs (`BackfillWriteSlot::hold`), so a stalled write keeps its slot.

**Sizing:** a healthy `insert_message` (contacts upsert plus the message
transaction) averaged 104 ms in production yesterday (p50 43 ms).
- **Capacity:** twenty slots admit about 200 messages/s while the database is
  healthy, and fewer as it slows.
- **Headroom:** that is above normal busy hours, which ran up to about 113 inserts/s
  counting live sync. It is still a bound where today 125–250 workers could all
  write at once; about 25 did during the stall.
- **During a large backfill:** the backlog drains more slowly instead of loading
  the primary.
- **Tuning:** the `email.backfill.write_slot` span records `waited_ms` and
  `in_flight`. If writes keep waiting while the database is healthy, raise the
  constant.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
