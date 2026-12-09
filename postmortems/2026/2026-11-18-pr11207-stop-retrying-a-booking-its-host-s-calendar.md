---
pr: 11207
title: "fix(calendar): stop retrying a booking its host's calendar refuses"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_scheduling"
paths:
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/models.rs"
  - "crates/calendar_scheduling/src/domain/recovery.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/inbound/router.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
  - "docs/design/calendar-scheduling-v1.md"
severity: user-facing
source: enriched
---

# fix(calendar): stop retrying a booking its host's calendar refuses

[#11207](https://github.com/macro-inc/macro/pull/11207), merged 2026-11-18.

## Symptom

Booking recovery retried permanently refused calendar writes indefinitely.

## Root cause

The calendar adapter mapped both pre-provider refusals and outages to `CalendarUnavailable`, so recovery could not distinguish them.

## Fix

Map definitive refusals to `CalendarRejected` and record `abandoned_at` in `calendar_scheduling/src/domain/recovery.rs`. Exclude abandoned work from retries and bound other failures while retaining uncertain booking reservations.

## How it was found

Development logs recorded hourly failures for a booking whose host had no writable calendar.

## Prevention

`calendar_scheduling/src/domain/service/test.rs`, `outbound/macro_services/test.rs`, and `outbound/postgres/test.rs` cover rejection classification and abandoned-operation recovery.

## Prior art

None found.
