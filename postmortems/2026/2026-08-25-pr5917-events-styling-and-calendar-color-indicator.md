---
pr: 5917
title: "fix(calendar): events styling and calendar color indicator"
date: 2026-08-25
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/EventContent.tsx"
  - "apps/web/src/features/calendar/types.ts"
severity: user-facing
source: enriched
---

# fix(calendar): events styling and calendar color indicator

[#5917](https://github.com/macro-inc/macro/pull/5917), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`EventContent.tsx` shows a dot for timed events in month view and a color bar elsewhere. `calendar.css` updates event backgrounds and focus outlines, and `types.ts` lets the calendar choose event display mode automatically.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
