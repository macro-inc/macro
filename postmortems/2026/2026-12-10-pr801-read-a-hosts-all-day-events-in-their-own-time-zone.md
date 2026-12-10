---
pr: 801
title: "fix(scheduling): read a host's all-day events in their own time zone"
date: 2026-12-10
area: "scheduling"
crates:
  - "calendar_scheduling_outbound"
paths:
  - "crates/calendar/calendar_scheduling/README.md"
  - "crates/calendar/calendar_scheduling/outbound/Cargo.toml"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services.rs"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services/test.rs"
  - "crates/calendar/calendar_scheduling/outbound/src/macro_services/test/booking_event.rs"
  - "postmortems/2026/2026-12-10-pr801-read-a-hosts-all-day-events-in-their-own-time-zone.md"
severity: user-facing
source: written
---

# fix(scheduling): read a host's all-day events in their own time zone

[#801](https://github.com/macro-inc/macro-internal/pull/801).

## Symptom

A booking page showed no times on a day when every host was free for part of
the afternoon. The first date it offered was two days later. The day was the
day before one host's weekly all-day busy event.

## Root cause

Booking busy time read an all-day event as its dates at UTC midnight, widened
by 14 hours before and 12 hours after so that it covered the day at every UTC
offset. For a host on Pacific time, an all-day event on Wednesday blocked
Tuesday from 2 AM and Thursday until 4 AM, so it hid the whole of Tuesday's
hours. The time zone the host's day runs in was available, but busy time never
read it.

## Fix

Busy time reads a host's time zone (their calendar setting, else their primary
calendar's) when one of their all-day events would block time, and blocks it
from midnight to midnight in that zone, starting after a skipped midnight on a
clock change. When the zone is unknown or cannot be read, the event keeps the
conservative cover, and the busy-time span counts those events. The listing
window reaches one more date, so an all-day event on the next UTC date in a
zone ahead of UTC is listed. The check before a booking is saved, approvals and
reschedule times read the same busy time.

## How it was found

A customer report. Rebuilding the reported link's days from stored data gave
no times on the reported day with the padding, and the two expected times with
the host's zone.

## Prevention

`macro_services/test.rs` checks that an all-day event blocks only its own day
in each host's zone, including the next UTC date for a host ahead of UTC;
covers every offset when the zone is unknown or unreadable; starts after a
skipped midnight and at the first of a repeated one; and that timed and free
all-day events never read the zone. Its fake lists all-day rows by date, as the
calendar service does.

## Prior art

- [#10476](https://github.com/macro-inc/macro/pull/10476) made booking busy time
  follow the calendars that count toward availability, as team availability
  does; all-day events were left on the padding.
- [#11497](https://github.com/macro-inc/macro/pull/11497) skipped full days in
  reschedule times; reschedule reads the same busy time, so it gets this fix
  too.
- [#8302](https://github.com/macro-inc/macro/pull/8302) loaded reschedule slots
  on the guest's local date; a date read in the wrong zone again.
