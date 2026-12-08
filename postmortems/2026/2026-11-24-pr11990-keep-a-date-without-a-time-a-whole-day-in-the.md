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
source: enriched
---

# fix(tasks): keep a date without a time a whole day in the dates picker

[#11990](https://github.com/macro-inc/macro/pull/11990), merged 2026-11-24.

## Symptom

Changing one end of a task date range could add a time to the other end. The picker
could also display or select a midnight time and calculate time-based lengths for an end
saved as a whole day.

## Root cause

Date moves reused timed durations for mixed ranges, and the picker and editor did not
consistently preserve which end's value was date-only.

## Fix

`apps/web/src/features/property/utils/start-due.ts` uses calendar-day moves and lengths
when an end has no time. `StartDueEditor.tsx`, `StartDueSelector.tsx`, and
`StartDueTimes.tsx` preserve the date-only end and omit a current time selection for it.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/utils/start-due.test.ts` and
`editors/popover/StartDueEditor.test.tsx` cover mixed precision, moving dates, and
preserving a newer edit across a failed save.

## Prior art

- [#11981](https://github.com/macro-inc/macro/pull/11981): Also preserves a no-time due date when picking a start time.
- [#11983](https://github.com/macro-inc/macro/pull/11983): Moves a date-only endpoint by calendar days in the timeline.
