---
pr: 11496
title: "fix(calendar): defer a Google sync round at the inbox's request limit"
date: 2026-11-19
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - ".sqlx/query-1f32f3e8dcd4dd51b6a7527ba5aec6b73ab4b024c16c78cfc5662f85501b9d7f.json"
  - ".sqlx/query-29f5d4bb559c022487fe75fb2ab223419db45519a5789ae85d70928b407496fa.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "crates/calendar_events/src/outbound/pg/test/changes.rs"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/calendar_backfill.rs"
  - "services/calendar_service/src/calendar_backfill_adapters.rs"
  - "services/calendar_service/src/calendar_ratelimit.rs"
severity: user-facing
source: enriched
---

# fix(calendar): defer a Google sync round at the inbox's request limit

[#11496](https://github.com/macro-inc/macro/pull/11496), merged 2026-11-19.

## Symptom

An inbox with many Google calendars could hit its local request limit every sync round, leaving the same calendars at the end unsynced.

## Root cause

The round treated the inbox-wide gate refusal as a per-calendar failure and kept walking the list. Redelivery started at the front again.

## Fix

Return `Deferred` from the request gate and stop the account round on the first refusal. Preserve the round start, release the lease, and defer the queue delivery so the next attempt can skip calendars already synced in that round.

## How it was found

_not recorded_

## Prevention

Calendar backfill tests cover deferral and resuming the same round without repeating finished calendars.

## Prior art

None found.
