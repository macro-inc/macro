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
source: enriched
---

# fix(calendar): all day event creation

[#6081](https://github.com/macro-inc/macro/pull/6081), merged 2026-08-31.

## Symptom

An all-day event creation preview could appear under existing events, and expanding the all-day row could push the calendar grid.

## Root cause

The calendar's selection rendering and row sizing did not handle an all-day preview as a separately stacked chip in the grid.

## Fix

Render all-day and month selections as preview chips with updated layering in `calendar.css` and `fullcalendar-multi-day-selection.ts`. Update all-day row sizing, event hover styling and calendar scroll indicator colors.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
