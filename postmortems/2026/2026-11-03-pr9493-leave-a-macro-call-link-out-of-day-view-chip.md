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
source: backfilled
---

# fix(calendar): leave a Macro call link out of day view chip locations

[#9493](https://github.com/macro-inc/macro/pull/9493), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Day view event chips printed an event's location verbatim, so a Macro call saved without a typed location showed its long join link under the time, on desktop and phone. The chip now reads the location through `removeCalendarMacroCall`, the rule event details and the mention card already use, so a location typed beside the call still shows and provider links or addresses are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/EventContent.test.tsx`

## Prior art

_not recorded_
