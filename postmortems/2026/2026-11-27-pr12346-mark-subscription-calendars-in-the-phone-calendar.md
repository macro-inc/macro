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
source: enriched
---

# fix(calendar): mark subscription calendars in the phone calendar lists

[#12346](https://github.com/macro-inc/macro/pull/12346), merged 2026-11-27.

## Symptom

Subscription calendars lacked their badge in the phone calendar drawer and Busy calendars settings list.

## Root cause

Both mobile rows rendered only the calendar name.

## Fix

Render the shared `SubscriptionMark` inside the checkbox label on both screens. Localize the accessible subscription label.

## How it was found

_not recorded_

## Prevention

Updated `views/mobile/calendar-settings-page.test.tsx` and `calendar-sidebar.test.tsx`.

## Prior art

None found.
