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
source: backfilled
---

# fix(calendar): keep month-end keyboard focus on a valid day

[#9244](https://github.com/macro-inc/macro/pull/9244), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Browsing from a month's last day to a shorter month can place mini-calendar keyboard focus on a disabled date, leaving no enabled day in the tab order.

## Fix

- Keep keyboard focus local and clamp it to a valid day in the browsed month.
- Preserve independent month browsing and leave the navigation overlay open after date selection.
- Cover shorter months, leap years, and keyboard month transitions in the existing sidebar tests.
- Update the calendar walkthrough.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx`

## Prior art

_not recorded_
