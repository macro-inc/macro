---
pr: 9493
title: "fix(calendar): leave a Macro call link out of day view chip locations"
date: 2026-11-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/EventContent.test.tsx"
  - "apps/web/src/features/calendar/components/EventContent.tsx"
  - "apps/web/src/features/calendar/utils/macro-call-link.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): leave a Macro call link out of day view chip locations

[#9493](https://github.com/macro-inc/macro/pull/9493), merged 2026-11-03.

## Symptom

Day-view chips could show a long in-app call link as the location.

## Root cause

`EventContent` displayed the raw location, including the join link inserted when no location was typed.

## Fix

`EventContent.tsx` reads the location through `calendarEventLocation` in `macro-call-link.ts`. The helper removes the in-app call link and keeps separately entered location text.

## How it was found

_not recorded_

## Prevention

`EventContent.test.tsx` covers the day-view location rendering.

## Prior art

None found.
