---
pr: 9244
title: "fix(calendar): keep month-end keyboard focus on a valid day"
date: 2026-10-30
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep month-end keyboard focus on a valid day

[#9244](https://github.com/macro-inc/macro/pull/9244), merged 2026-10-30.

## Symptom

Browsing from a long month to a shorter month could leave the mini-calendar without a keyboard-focusable day.

## Root cause

The day carried into the browsed month could exceed its number of days and identify a disabled date.

## Fix

`CalendarMiniCalendar` tracks focus locally and clamps the day to the selected month's valid range. Month browsing remains independent of date selection.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx` covers shorter months, leap years, and keyboard transitions.

## Prior art

- [#9240](https://github.com/macro-inc/macro/pull/9240): Decoupled mini-calendar month browsing from date navigation.
