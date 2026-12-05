---
pr: 13073
title: "fix(calendar): close an open menu without starting an event"
date: 2026-12-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/components/CalendarCreateMenu.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearch.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSearchFilters.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/menus.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/menus.html"
  - "apps/web/src/features/calendar/browser-test/menus.tsx"
  - "apps/web/src/features/calendar/browser-test/stubs/view-create-button.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/components/CalendarSettingsDropdown.tsx"
  - "apps/web/src/features/calendar/components/PeriodSelector.tsx"
  - "apps/web/src/features/calendar/components/calendar-color-picker.tsx"
  - "apps/web/src/features/calendar/components/month-picker/MonthPickerPopover.tsx"
  - "apps/web/src/features/calendar/utils/open-event-outside-press.test.ts"
  - "apps/web/src/features/calendar/utils/open-event-outside-press.ts"
  - "apps/web/src/features/scheduling/calendar-actions.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): close an open menu without starting an event

[#13073](https://github.com/macro-inc/macro/pull/13073), merged 2026-12-02.

## Symptom

Clicking empty calendar grid time to dismiss a menu could also open a new event draft.

## Root cause

The outside press reached FullCalendar selection after the overlay processed it.

## Fix

Calendar menus and popovers use `closeMenuWithoutCreatingEvent` for outside pointer presses. The guard suppresses grid selection for the mouse or pen press that closes the overlay.

## How it was found

_not recorded_

## Prevention

`calendar/browser-test/menus.browser.e2e.ts` exercises menu dismissal over the grid, and `open-event-outside-press.test.ts` covers the guard.

## Prior art

None found.
