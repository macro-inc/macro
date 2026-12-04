---
pr: 6192
title: "fix(calendar): merge consecutive working-location events into one bar"
date: 2026-09-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "apps/web/src/features/calendar/utils/working-location-events.test.ts"
  - "apps/web/src/features/calendar/utils/working-location-events.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): merge consecutive working-location events into one bar

[#6192](https://github.com/macro-inc/macro/pull/6192), merged 2026-09-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Google delivers a working-location like "Office" as a separate per-weekday recurring event, so a Mon–Fri run arrived as five one-day chips instead of Google Calendar's single continuous bar. This merges consecutive all-day working-location occurrences (same calendar, title, and location) into one spanning event at the render boundary in `CalendarGrid`, keeping the representative occurrence's id so click, color, and detail still resolve to the real event.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/utils/working-location-events.test.ts`

## Prior art

_not recorded_
