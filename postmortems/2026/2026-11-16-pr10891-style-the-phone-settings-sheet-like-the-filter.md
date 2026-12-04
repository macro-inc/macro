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
source: backfilled
---

# fix(calendar): style the phone settings sheet like the filter drawer

[#10891](https://github.com/macro-inc/macro/pull/10891), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

The calendar rows in the phone settings sheet (the calendar header's gear) drew every selected row as its own pill. An account's shown calendars stacked as separate pills, and an account row's selection stopped short of its expand caret. The other mobile drawer selectors don't look like this.

## Fix

The sheet now uses the mobile filter drawer's pattern (Tasks › Filters on a phone): each group is its own card, and `MobileFilterDrawer.Option` joins neighbouring selected options into one selection. The pattern is reused as is; the shared drawer components are unchanged.

- **Calendars** (`MobileCalendarVisibility` in `CalendarSettingsDropdown.tsx`):
  - Each account is its own `MobileDrawer.Section` card, 12px apart, as the filter drawer spaces its groups.
  - The account header still shows or hides all of its calendars, with a minus while only some show. Its selection now fills the whole row, caret included: the background sits on the row around its two buttons.
  - Expanding an account lists its calendars as `MobileFilterDrawer.Option`s, so adjacent shown calendars join, and a hidden one splits them, as unselected statuses do in the Tasks filter.
- **Other sections** (`CalendarSettingsDropdown.tsx`, `PeriodSelector.tsx`):
  - Period, Week starts on and Time format become `Option selectionMode="single"`, as the filter drawer's Sort and Group are. Single choices never join, so they look as before apart from the check.
  - Show weekends becomes a checkbox `Option`.
  - The whole sheet now marks selection the same way: an ink check, per the mobile rule, instead of the accent check it used before.
  - Single choices report `role="radio"` inside a `radiogroup` named by its section label, as the filter drawer's Sort and Group do, instead of `aria-pressed`.
- `docs/agent-guide/calendar.md` describes the layout.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
