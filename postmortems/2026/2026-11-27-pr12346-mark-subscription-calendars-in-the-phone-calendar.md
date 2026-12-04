---
pr: 12346
title: "fix(calendar): mark subscription calendars in the phone calendar lists"
date: 2026-11-27
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.test.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/PeriodSelector.tsx"
  - "apps/web/src/features/calendar/components/SourceControls.tsx"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "docs/agent-guide/calendar.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: backfilled
---

# fix(calendar): mark subscription calendars in the phone calendar lists

[#12346](https://github.com/macro-inc/macro/pull/12346), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The phone calendar drawer and the phone Settings page's Busy calendars list showed only a calendar's name, so holidays, birthdays and calendars added by URL lost the subscription mark that the desktop sidebar and Settings → Calendar show. Both rows now render the existing `SubscriptionMark` after the name, inside the checkbox label as the desktop sidebar does, so the checkbox keeps "Subscription calendar" in its name. That label now comes from the new `calendar.subscriptionCalendar` message, with the same English, because both phone surfaces are translated and it is part of the checkbox's accessible name. A Busy calendars name with no break points wraps instead of running into the mark.

Unrelated work included: `CalendarSettingsDropdown`'s phone sheet could no longer open. It rendered only on narrow touch screens, but the dropdown is mounted only from the desktop calendar sidebar, which renders only off touch since the phone drawer and Settings page replaced it. The sheet is removed along with what only it used (`MobilePeriodControls` and its `onSelect` hook, five control helpers, the `calendar.periodLabel` message) and the file's entry in the device-composition baseline. The calendar agent guide now lists every surface with the mark and no longer says phones show a sync failure under a calendar's name.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/views/mobile/calendar-settings-page.test.tsx`
- `apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.test.tsx`

## Prior art

_not recorded_
