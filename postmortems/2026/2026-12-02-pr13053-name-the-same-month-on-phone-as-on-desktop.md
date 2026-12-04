---
pr: 13053
title: "fix(calendar): name the same month on phone as on desktop"
date: 2026-12-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-drawer.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-drawer.tsx"
  - "apps/web/src/features/calendar/primitives/create-month-wheel-picker.test.ts"
  - "apps/web/src/features/calendar/primitives/create-month-wheel-picker.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): name the same month on phone as on desktop

[#13053](https://github.com/macro-inc/macro/pull/13053), merged 2026-12-02.

## Symptom

A calendar week spanning two months could show different month labels on phone and desktop.

## Root cause

The phone month sheet derived its title from the first visible day, while the desktop title used the calendar's current date.

## Fix

Use the same date in `MonthDrawer` and its wheels, and keep that date's week within the month when the user changes months.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/views/mobile/month-drawer.test.tsx` and `features/calendar/primitives/create-month-wheel-picker.test.ts` cover matching titles and week preservation.

## Prior art

None found.
