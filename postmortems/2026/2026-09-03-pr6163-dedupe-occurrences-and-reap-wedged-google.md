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
source: enriched
---

# fix(calendar): dedupe occurrences and reap wedged Google backfills

[#6163](https://github.com/macro-inc/macro/pull/6163), merged 2026-09-03.

## Symptom

Calendar backfill could hit a PostgreSQL 23505 error and stay pending indefinitely.

## Root cause

`map_upsert` emitted duplicate keys for provider instances of the same occurrence. The occurrence write rejected duplicates, and stale published jobs and dead leases had no recovery path.

## Fix

Deduplicate in `google.rs` with live occurrences taking precedence and upsert conflicting rows in `pg.rs`. Run a reaper to rearm stalled pending jobs and jobs with expired leases.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/outbound/google/test.rs` adds `duplicate_instances_collapse_to_one_live_occurrence`. Repository coverage in `outbound/pg/test.rs` is also updated.

## Prior art

None found.
