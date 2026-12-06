---
pr: 13209
title: "fix(calendar): fill events with the color picked for their calendar"
date: 2026-12-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/month/MonthGrid.tsx"
  - "apps/web/src/features/calendar/browser-test/colors.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/colors.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaEventRow.tsx"
  - "apps/web/src/features/calendar/core/calendar-color.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-color.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-sources.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): fill events with the color picked for their calendar

[#13209](https://github.com/macro-inc/macro/pull/13209), merged 2026-12-03.

## Symptom

A calendar swatch displayed the selected color, while its events showed a different shade.

## Root cause

The event stylesheet clamped the fill color for every source, including calendars whose color a user picked.

## Fix

Calendar sources mark chosen colors, and `calendarEventColorStyle` applies them directly in grid, month, and agenda views with text ink chosen for contrast. Provider defaults retain their existing fill treatment.

## How it was found

_not recorded_

## Prevention

`calendar/hooks/use-calendar-color.test.tsx` updates the selected-color logic coverage.

## Prior art

- [#5917](https://github.com/macro-inc/macro/pull/5917): Updated the calendar event styling and color indicator.
