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
source: enriched
---

# fix(calendar): title a week by the days it shows when weekends are hidden

[#13088](https://github.com/macro-inc/macro/pull/13088), merged 2026-12-02.

## Symptom

With weekends hidden, a Calendar week could show weekdays in one month but title itself with the preceding month's name. Some month selections could land in the neighboring month.

## Root cause

Calendar labels and month pickers used the navigation date even when that weekend day was outside the displayed range.

## Fix

Use `calendarTitleDate` in `calendar/core/page-range.ts` to title the visible page. Use `calendarMonthTarget` for desktop and mobile month selection to move to a weekday of the chosen month when needed.

## How it was found

_not recorded_

## Prevention

`calendar/core/page-range.test.ts`, `calendar-view/components/Header.test.tsx`, and `views/mobile/month-drawer.test.tsx` cover visible dates and month selection.

## Prior art

- [#13053](https://github.com/macro-inc/macro/pull/13053): Aligned phone and desktop Calendar month labels.
