---
pr: 5641
title: "fix(calendar): multi-day events rendering"
date: 2026-08-13
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/CalendarPage.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/events/EventContent.test.tsx"
  - "apps/web/src/features/calendar/events/EventContent.tsx"
  - "apps/web/src/features/calendar/events/event-mapper.ts"
  - "apps/web/src/features/calendar/events/multi-day-rendering.ts"
  - "apps/web/src/features/calendar/events/multi-day-selection-rendering.ts"
  - "apps/web/src/features/calendar/events/types.ts"
severity: user-facing
source: enriched
---

# fix(calendar): multi-day events rendering

[#5641](https://github.com/macro-inc/macro/pull/5641), merged 2026-08-13.

## Symptom

The calendar rendered multi-day events incorrectly.

## Root cause

_not recorded_

## Fix

`event-mapper.ts` uses a local-date display range for multi-day timed events, and `EventContent.tsx` follows the rendered event's all-day flag. `CalendarPage.tsx` and the selection-rendering helper coordinate multi-day selection previews.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/events/EventContent.test.tsx` updates coverage for the rendered event layout.

## Prior art

None found.
