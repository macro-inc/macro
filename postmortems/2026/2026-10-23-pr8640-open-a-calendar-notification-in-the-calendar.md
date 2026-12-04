---
pr: 8640
title: "fix(calendar): open a calendar notification in the calendar split that is already open"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-navigation.test.ts"
  - "apps/web/src/features/calendar-view/calendar-navigation.ts"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-calendar-preview.test.ts"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/home/home-view.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(calendar): open a calendar notification in the calendar split that is already open

[#8640](https://github.com/macro-inc/macro/pull/8640), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

With Calendar open in one split, clicking a calendar row in Home (a join request or an event reminder) opened a second calendar inside Home's own pane, showing the event twice. The notifications panel, toasts and desktop notifications already retarget the open Calendar split through `openCalendarView`.

## Fix

- When a Calendar split is open, a Home calendar row retargets it through `openCalendarView` instead of opening Home's inline calendar. Join requests and reminders both come through this path, since Home lists them as rows of the event.
- A click or Enter also focuses that split. Arrow-key browsing and the next-row preview after a row action move it without taking focus from Home's list, so keyboard navigation keeps working. That is a new `activate` option on `openCalendarView`, defaulting to the current behavior, plus an `activate` flag Home's list passes to its preview callback.
- Without an open Calendar, Home opens the event inline as before. Shift-click and phones are unchanged: both already go through `openCalendarView`, which reuses an open Calendar split.
- The navigation agent guide describes it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/calendar-navigation.test.ts`
- `apps/web/src/features/home/home-calendar-preview.test.ts`

## Prior art

_not recorded_
