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
source: backfilled
---

# fix(calendar): improve mobile header and today navigation

[#9292](https://github.com/macro-inc/macro/pull/9292), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

The phone calendar header truncates the year, and Go to today has no visible effect when today is already selected but the grid is scrolled to a different hour.

## Fix

- Show only the month in the phone header, keeping full month/year choices in the picker.
- Return to today's date and scroll Day/Week to the current time after the grid renders; cancel the pending scroll when another navigation supersedes it.
- Cover Today navigation and cancellation with regression tests.
- Keep the Today press fill inset from the header rim and prevent ghost buttons from retaining hover paint after touch taps.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/CalendarPagerContext.test.tsx`

## Prior art

_not recorded_
