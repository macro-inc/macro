---
pr: 8671
title: "fix(calendar): name the weekday of a weekly rule without BYDAY in event details"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/utils/recurrence.test.ts"
  - "apps/web/src/features/calendar/utils/recurrence.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): name the weekday of a weekly rule without BYDAY in event details

[#8671](https://github.com/macro-inc/macro/pull/8671), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Event details described `RRULE:FREQ=WEEKLY;COUNT=3` as "Weekly · 3 occurrences" without the day. Since #8663, the composer reads such a rule as repeating on the start's weekday and shows "Weekly on Saturday · 3 occurrences", so details and composer disagreed. A weekly rule without `BYDAY` repeats on the start's weekday (RFC 5545), but the details formatter only reads the lines and never knew the start.

## Fix

- `formatRecurrenceDescription` (`features/calendar/utils/recurrence.ts`) takes an optional `start`. For a weekly rule without `BYDAY`, it names that weekday the way an explicit `BYDAY` is named. Callers that pass no start are unchanged: the composer's own descriptions are built from rules that already carry `BYDAY`.
- `eventRecurrenceDescription`, used by event details on the desktop popover and the phone drawer and by Forward by email's summary, passes the occurrence's original slot. That is its `occurrenceKey`, which a moved occurrence keeps, read in the event's own time zone, as the composer reads the start since #8663. All-day keys are read as local dates.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/recurrence.test.ts`

## Prior art

_not recorded_
