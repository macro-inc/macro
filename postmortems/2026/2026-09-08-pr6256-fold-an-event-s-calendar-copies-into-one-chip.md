---
pr: 6256
title: "fix(calendar): fold an event's calendar copies into one chip with a color bar per calendar"
date: 2026-09-08
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/calendar-sidebar-preview.tsx"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/EventContent.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.ts"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/calendar/utils/event-attribution.test.ts"
  - "apps/web/src/features/calendar/utils/event-guest-editing.test.ts"
  - "apps/web/src/features/calendar/utils/working-location-events.test.ts"
  - "apps/web/src/lib/core/component/AI/component/tool/calendar/event-preview-model.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(calendar): fold an event's calendar copies into one chip with a color bar per calendar

[#6256](https://github.com/macro-inc/macro/pull/6256), merged 2026-09-08.

## Symptom

The calendar displayed the same event more than once when it appeared on several visible calendars.

## Root cause

`use-calendar-occurrence-data.ts` flattened `mapCalendarOccurrenceChips` results into one chip per calendar copy.

## Fix

`types.ts` maps each occurrence to one chip using its first visible copy and tracks all visible calendars. The event, sidebar summary, and details popover render a color segment for each visible calendar.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/types.test.ts` updates occurrence mapping coverage for the one-chip representation.

## Prior art

- [#6212](https://github.com/macro-inc/macro/pull/6212): Introduced per-copy calendar chips.
