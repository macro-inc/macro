---
pr: 8405
title: "fix(calendar): use dropdown for month picker on desktop"
date: 2026-10-21
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/MonthDrawer.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): use dropdown for month picker on desktop

[#8405](https://github.com/macro-inc/macro/pull/8405), merged 2026-10-21.

## Symptom

The calendar month picker opened as a bottom drawer in desktop browsers.

## Root cause

`MonthDrawer` always used `MobileDrawer` regardless of the input device.

## Fix

`MonthDrawer.tsx` uses a dropdown with menu presentation on desktop and retains the drawer's radio-group presentation on touch. Both use the same trigger content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
