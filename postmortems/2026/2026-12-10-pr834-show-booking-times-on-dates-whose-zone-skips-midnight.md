---
pr: 834
title: "fix(scheduling): show booking times on dates whose zone skips midnight"
date: 2026-12-10
area: "scheduling"
crates:
  - "calendar_scheduling_core"
  - "calendar_scheduling_outbound"
paths:
  - "crates/calendar/calendar_scheduling/core/src/availability.rs"
  - "crates/calendar/calendar_scheduling/core/src/service.rs"
  - "crates/calendar/calendar_scheduling/core/src/service/test/replacement.rs"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services.rs"
  - "postmortems/2026/2026-12-10-pr834-show-booking-times-on-dates-whose-zone-skips-midnight.md"
severity: user-facing
source: written
---

# fix(scheduling): show booking times on dates whose zone skips midnight

[#834](https://github.com/macro-inc/macro-internal/pull/834).

## Symptom

When the visitor's or the schedule's time zone moves its clocks at midnight
(America/Santiago in September, Africa/Cairo in April), the booking and
reschedule pages failed on the transition date and the day before instead of
showing their times, and booking or moving a meeting into those dates failed.

## Root cause

`day_bounds` started each day at local midnight with
`from_local_datetime(midnight).earliest()` and returned `Error::Conflict` when
that midnight does not exist. The day before needs the transition date's start
as its end, so it failed too.

## Fix

A day starts at the earliest local midnight, or at the end of the gap when
midnight is skipped (`chrono_tz::GapInfo`), as team availability's
`day_boundary` already does. The outbound adapter's copy of that rule moves
into core as `availability::day_start`, so `day_bounds` and the busy-time
reader share one.

## How it was found

Reading the scheduling code while fixing how booking pages read all-day events
(#801).

## Prevention

`visitor_day_bounds_start_after_a_skipped_midnight` checks both example zones
on their transition date and the day before; it failed with `Conflict` before
the fix.

## Prior art

- [#801](https://github.com/macro-inc/macro-internal/pull/801): booking busy time for all-day events gained the same gap fallback in the outbound adapter; every place that builds a local day boundary needs it.
- [macro#8302](https://github.com/macro-inc/macro/pull/8302): added the DST test for `day_bounds` with US transitions only, where midnight always exists, so the skipped-midnight case stayed untested.
- [macro#7741](https://github.com/macro-inc/macro/pull/7741): introduced `day_boundary` with the `GapInfo` fallback that this fix copies.
