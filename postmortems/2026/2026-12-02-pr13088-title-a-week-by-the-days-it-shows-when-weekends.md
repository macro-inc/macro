---
pr: 13088
title: "fix(calendar): title a week by the days it shows when weekends are hidden"
date: 2026-12-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.test.tsx"
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-drawer.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-drawer.tsx"
  - "apps/web/src/features/calendar/core/page-range.test.ts"
  - "apps/web/src/features/calendar/core/page-range.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): title a week by the days it shows when weekends are hidden

[#13088](https://github.com/macro-inc/macro/pull/13088), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

With weekends hidden, a Day, 3 days or Week page can open on a weekend day it does not show (Today on a Sunday), and both the desktop title and the phone month island named that hidden day's month, so Mon Dec 1 to Fri Dec 5, 2025 read "November 2025". The header now titles the page by the nearest day it shows (`calendarTitleDate`, beside the page range in `core/page-range.ts`). That exposed a picker case: a chosen month whose 1st (or, on the phone wheels in Week view, kept day) is a hidden weekend in a week showing only the neighbouring month now moves to that month's nearest weekday (`calendarMonthTarget`), so the pick lands on a page of the month it names; other weeks, Month, Agenda, Go to date and Today are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/Header.test.tsx`
- `apps/web/src/features/calendar-view/views/mobile/month-drawer.test.tsx`
- `apps/web/src/features/calendar/core/page-range.test.ts`

## Prior art

_not recorded_
