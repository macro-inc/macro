---
pr: 10891
title: "fix(calendar): style the phone settings sheet like the filter drawer"
date: 2026-11-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/PeriodSelector.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): style the phone settings sheet like the filter drawer

[#10891](https://github.com/macro-inc/macro/pull/10891), merged 2026-11-16.

## Symptom

Phone calendar settings rendered each selected calendar as an isolated pill, and the account selection background stopped before the expand control.

## Root cause

`CalendarSettingsDropdown.tsx` styled calendar options individually instead of using the shared mobile filter option grouping.

## Fix

`MobileCalendarVisibility` groups calendars into account cards and colors the complete selected account row. Calendar rows and `PeriodSelector.tsx` use `MobileFilterDrawer.Option` to match the mobile filter drawer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
