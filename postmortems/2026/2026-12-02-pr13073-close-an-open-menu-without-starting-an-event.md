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
source: backfilled
---

# fix(calendar): close an open menu without starting an event

[#13073](https://github.com/macro-inc/macro/pull/13073), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A click on empty grid time that closed an open calendar menu or popover (New, Booking links, the month picker, the view switcher, settings, search, the sidebar's pickers) also reached FullCalendar and opened a New event draft there. Each of those now passes `closeMenuWithoutCreatingEvent` as its `onPointerDownOutside`, which cancels a primary mouse or pen press on empty grid time and arms the selection suppression event details already use, so that click only closes the menu and the next one creates; touch is unchanged. A backend-free browser test (`menus.browser.e2e.ts`) drives the real New menu and color picker, which fail without their guard, plus the month picker and a modal menu over a selectable week.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/browser-test/menus.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/menus.html`
- `apps/web/src/features/calendar/browser-test/menus.tsx`
- `apps/web/src/features/calendar/browser-test/stubs/view-create-button.tsx`
- `apps/web/src/features/calendar/browser-test/vite.config.ts`
- `apps/web/src/features/calendar/utils/open-event-outside-press.test.ts`

## Prior art

_not recorded_
