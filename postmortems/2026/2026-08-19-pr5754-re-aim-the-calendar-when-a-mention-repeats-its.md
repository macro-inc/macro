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
source: enriched
---

# fix(calendar): re-aim the calendar when a mention repeats its target

[#5754](https://github.com/macro-inc/macro/pull/5754), merged 2026-08-19.

## Symptom

Clicking a calendar mention a second time could activate the calendar split without selecting the event.

## Root cause

`CalendarBlockAdapter` discarded an aim request when it matched the already targeted occurrence. The focused chip could also be outside the visible hours.

## Fix

`calendar-target-request.ts` creates a fresh request ID for repeated aims while retaining stale-request checks. `Page.tsx` uses the shared `time-grid-scroller.ts` helper to bring the focused event chip into view.

## How it was found

A report described an intermittent calendar flash and a click that left the event unselected.

## Prevention

No new regression test added.

## Prior art

- [#5736](https://github.com/macro-inc/macro/pull/5736): Earlier fix for aiming calendar deep links at their target event.
