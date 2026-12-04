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
source: backfilled
---

# fix(calendar): align weekday headers with local event dates

[#13451](https://github.com/macro-inc/macro/pull/13451), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Month headers formatted FullCalendar's synthetic UTC weekday markers as local dates. In negative UTC offsets, every label moved back one day: Thursday dates and events appeared under Wednesday, and a Sunday-first month began with a Saturday label. The underlying event dates and week-start ranges were already correct.

## Fix

- Use FullCalendar's shared date formatter for weekday and day labels, with the interface locale and the existing Sunday-zero week-start setting.
- Preserve local date arithmetic instead of shifting events or applying a second week-start offset.
- Cover Month, Week, Day, Three Day, Agenda, and the mini calendar across both supported week starts, month boundaries, DST transitions, negative and positive UTC offsets, and interface-language changes.
- Document the UTC-marker boundary in the calendar guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/core/page-range.test.ts`
- `apps/web/src/lib/fullcalendar-solid/FullCalendar.test.tsx`

## Prior art

_not recorded_
