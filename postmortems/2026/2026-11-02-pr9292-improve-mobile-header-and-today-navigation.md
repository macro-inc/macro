---
pr: 9292
title: "fix(calendar): improve mobile header and today navigation"
date: 2026-11-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Button.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarPagerContext.tsx"
  - "apps/web/src/features/calendar/components/MonthDrawer.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): improve mobile header and today navigation

[#9292](https://github.com/macro-inc/macro/pull/9292), merged 2026-11-02.

## Symptom

The phone calendar header could truncate the year. Go to today could appear to do
nothing when today was already selected and the grid was scrolled away from the current
time.

## Root cause

The phone header used a full month-and-year label, and Today only changed the date
without requesting a new time scroll.

## Fix

`apps/web/src/features/calendar/components/MonthDrawer.tsx` uses a month-only phone
label and keeps month and year choices in the picker. `CalendarPagerContext.tsx` scrolls
day and week views to the current time after render and cancels a superseded scroll.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx` covers Today
navigation and pending scroll cancellation.

## Prior art

None found.
