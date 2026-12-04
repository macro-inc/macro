---
pr: 11990
title: "fix(tasks): keep a date without a time a whole day in the dates picker"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/editors/popover/StartDueEditor.test.tsx"
  - "apps/web/src/features/property/editors/popover/StartDueEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueSelector.tsx"
  - "apps/web/src/features/property/editors/selectors/StartDueTimes.tsx"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
severity: user-facing
source: backfilled
---

# fix(tasks): keep a date without a time a whole day in the dates picker

[#11990](https://github.com/macro-inc/macro/pull/11990), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes three things in the dates picker when one end was saved without a time and the other with one: Change day (the start day moved a due date that had no time and gave it one), the footer and the due time list (lengths counted from a date that has no time), and the time list of a date without a time (it offered 12:00 AM as its current time, which Enter saved).

- **Change day.** `pickTimedDay` keeps an end without a time a whole day, moved by calendar days at the time it is held at (midnight, or the end of the day a suggestion picked), and gives it no length to keep: a start day past the due date takes the due date to that day. A start moved from Nov 25 to Nov 28 beside a whole-day due date of Nov 26 now leaves the due date as Nov 28 with no time, where it used to save Nov 29 11:59 PM with a time.
- **Midnight due dates.** A due date without a time held at midnight that would sit before a timed start on its own day is held at the end of that day instead, from Change day or a picked start time, so it stays a whole day and the server never pulls the start back to it. This replaces the zero-length result a start time picked past such a due date gave before.
- **Who owns the whole-day flag.** The picks now say which end is a whole day (a picked time gives an end one; Clear drops it with the end), and the editor no longer clears it for every edited end. The editor saves a whole-day end without a time and tracks each end's saved precision, so a failed save shows an end as the server holds it (a half-failed Add time no longer shows the unsaved due date at 12:00 AM).
- **Lengths and the current time.** The footer counts calendar days, and the due time list keeps its times but drops its length labels, when either end has no time. An end without a time has no current row in its time list, so Enter picks nothing; Up from no row now starts at the last time rather than the one before it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/popover/StartDueEditor.test.tsx`
- `apps/web/src/features/property/utils/start-due.test.ts`

## Prior art

_not recorded_
