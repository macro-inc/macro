---
pr: 5754
title: "fix(calendar): re-aim the calendar when a mention repeats its target"
date: 2026-08-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/CalendarBlockAdapter.tsx"
  - "apps/web/src/features/block-calendar/calendar-target-request.test.ts"
  - "apps/web/src/features/block-calendar/calendar-target-request.ts"
  - "apps/web/src/features/block-calendar/components/Page.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.tsx"
  - "apps/web/src/features/calendar/utils/time-grid-scroller.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): re-aim the calendar when a mention repeats its target

[#5754](https://github.com/macro-inc/macro/pull/5754), merged 2026-08-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a calendar mention while the calendar was already aimed at that occurrence dropped the request, so the click only swapped the active split and left the event unselected — the reported flash and the dead click are the same bug, and the first click on a mention always worked which is why it read as intermittent. Every aim now mints a fresh request id (the `requestId < latestRequestId` check already covered the staleness the removed guard was written for), and the focused chip is scrolled into the hour grid so a target outside the scrolled hours is actually visible. The fix sits in the block adapter, so it covers the mention, soup-row and sidebar paths that all retarget the singleton calendar.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-calendar/calendar-target-request.test.ts`

## Prior art

_not recorded_
