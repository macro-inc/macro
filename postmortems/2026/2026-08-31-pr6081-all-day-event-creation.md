---
pr: 6081
title: "fix(calendar): all day event creation"
date: 2026-08-31
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/calendar-sidebar-preview.tsx"
  - "apps/web/src/features/block-calendar/components/Page.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/CalendarGridSkeleton.tsx"
  - "apps/web/src/features/calendar/utils/fullcalendar-multi-day-selection.ts"
  - "apps/web/src/lib/core/component/VerticalScrollIndicators.tsx"
severity: user-facing
source: backfilled
---

# fix(calendar): all day event creation

[#6081](https://github.com/macro-inc/macro/pull/6081), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixes calendar event hover styling
- Fixes all day new event previews showing under existing all day events
- Updates the all day row to resize in height without pushing the rest of the calendar grid
- Updates scroll indicators component to support color prop and update calendar to use proper color for scroll indicators

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
