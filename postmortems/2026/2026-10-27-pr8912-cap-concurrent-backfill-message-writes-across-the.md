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
source: enriched
---

# fix(email): cap concurrent backfill message writes across the fleet

[#8912](https://github.com/macro-inc/macro/pull/8912), merged 2026-10-27.

## Symptom

A large inbox backfill degraded the primary database for about an hour.

## Root cause

Email tasks ran independent backfill workers and each message used its own transaction. The existing per-mailbox request gate did not limit fleet-wide database writes.

## Fix

`backfill_write_slots.rs` shares a 20-slot Redis limit across tasks. The backfill handler defers work if it cannot obtain a slot within ten seconds.

## How it was found

Production queue and database metrics showed elevated backfill traffic and insert rates during the stall.

## Prevention

`services/email_service/src/util/redis/backfill_write_slots/test.rs` covers slot behavior, and `services/email_service/src/pubsub/backfill/deferral/test.rs` covers the deferral.

## Prior art

None found.
