---
pr: 11497
title: "fix(calendar): skip full days in reschedule times"
date: 2026-11-19
area: "calendar"
crates:
  - "calendar_scheduling"
paths:
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/ports.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): skip full days in reschedule times

[#11497](https://github.com/macro-inc/macro/pull/11497), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

The replacement times offered for a reschedule ignored the booking link's daily limit. A day that was already full still offered times, and the move then refused them with a conflict.

## Fix

- `domain/service.rs`: `replacement_slots`, which backs the booker's reschedule page, the host's reschedule slots and the AI tool, skips a schedule-local day the shared daily count says is full. It uses the same count as the booking page and `move_booking`, on the same day bounds (`day_bounds(&record.schedule, date)`) and the booking's snapshot limit (`record.event.daily_limit`), as the move does. The booking being moved never takes a place from itself, so its own day stays open to it.
- `domain/ports.rs` and `outbound/postgres.rs`: `daily_bookings` gains `exclude` (the booking being moved), which goes to the existing `count_daily_bookings`. Booking-page slot listing passes `None` as before.
- Tests:
  - Service: a full day offers no replacement times, though it did before it filled, and refuses the move. The booking's own day still offers times. This fails without the check.
  - Storage: a move excluded from the count takes no place on either of its days.
- README: one sentence on reschedule times.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
