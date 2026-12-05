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
source: enriched
---

# fix(calendar): merge consecutive working-location events into one bar

[#6192](https://github.com/macro-inc/macro/pull/6192), merged 2026-09-03.

## Symptom

Consecutive all-day working locations appeared as separate one-day chips.

## Root cause

The calendar provider supplied separate occurrences and `CalendarGrid` mapped each input event independently.

## Fix

Merge adjacent matching working locations at the render boundary by calendar, title and location. Retain the original occurrence IDs so highlighting and selection can target any day represented by the merged bar.

## How it was found

_not recorded_

## Prevention

Add tests for working-location merging in `features/calendar/utils/working-location-events.test.ts`.

## Prior art

None found.
