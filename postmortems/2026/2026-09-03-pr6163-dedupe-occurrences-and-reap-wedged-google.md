---
pr: 6163
title: "fix(calendar): dedupe occurrences and reap wedged Google backfills"
date: 2026-09-03
area: "calendar"
crates:
  - "calendar_events"
  - "email_service"
paths:
  - ".sqlx/query-44925c9a6539cc5f2f6ffad704289a3ba71669803ffed78fbfae2b6ab3dd509b.json"
  - ".sqlx/query-b887c6da665cc66e008638eba2cab4e89d5054152d7503868b91984454eee088.json"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/outbound/google.rs"
  - "crates/calendar_events/src/outbound/google/test.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "services/email_service/src/calendar_outbox.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): dedupe occurrences and reap wedged Google backfills

[#6163](https://github.com/macro-inc/macro/pull/6163), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Google's instances feed can put two entries on one occurrence key, so `map_upsert` emitted duplicate `(event_id, occurrence_key)` rows that crashed `replace_occurrences` on 23505 and dead-lettered the whole backfill into a permanent `pending` wedge. This collapses duplicate occurrences (live over cancelled) and makes the write `ON CONFLICT DO UPDATE`, and adds a reaper that re-arms pending jobs whose outbox is published-but-stale and running jobs behind a dead lease. Once deployed the reaper self-heals the three stuck accounts, so no manual prod republish is needed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
