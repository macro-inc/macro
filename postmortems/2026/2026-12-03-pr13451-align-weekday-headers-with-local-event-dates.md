---
pr: 13451
title: "fix(calendar): align weekday headers with local event dates"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/core/page-range.test.ts"
  - "apps/web/src/lib/fullcalendar-solid/FullCalendar.test.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): align weekday headers with local event dates

[#13451](https://github.com/macro-inc/macro/pull/13451), merged 2026-12-03.

## Symptom

Calendar month weekday headers could shift back a day in negative UTC offsets, placing dates and events under the wrong weekday labels.

## Root cause

The grid formatted FullCalendar's synthetic UTC weekday markers as local dates.

## Fix

In `CalendarGrid.tsx`, weekday headers use FullCalendar's own date formatter and existing week-start setting. Date arithmetic remains local for the range and event columns.

## How it was found

_not recorded_

## Prevention

`calendar/core/page-range.test.ts` and `fullcalendar-solid/FullCalendar.test.tsx` cover week starts, time zones, DST, and labels across views.

## Prior art

None found.
