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
source: backfilled
---

# fix(calendar): fold an event's calendar copies into one chip with a color bar per calendar

[#6256](https://github.com/macro-inc/macro/pull/6256), merged 2026-09-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since #6212 an event Google carries on several calendars rendered once per copy, so a subscribed calendar that re-carries your primary events doubled every standup. It now renders as one chip showing the first shown copy, with one thin color bar per shown calendar (the details popover's color square splits the same way), so duplicates collapse while each calendar's color still shows.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/types.test.ts`
- `apps/web/src/features/calendar/utils/event-attribution.test.ts`
- `apps/web/src/features/calendar/utils/event-guest-editing.test.ts`
- `apps/web/src/features/calendar/utils/working-location-events.test.ts`

## Prior art

_not recorded_
