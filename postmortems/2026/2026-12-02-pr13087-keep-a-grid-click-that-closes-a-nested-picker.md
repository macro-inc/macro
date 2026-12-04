---
pr: 13087
title: "fix(calendar): keep a grid click that closes a nested picker from starting an event"
date: 2026-12-02
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/date-time-range/DesktopCalendarTime.tsx"
  - "apps/web/src/components/timezone-select/TimezoneSelect.tsx"
  - "apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/browser-test/fixture.tsx"
  - "apps/web/src/features/calendar-view/components/EventGuests.tsx"
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/composer.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/ComposerGuestSelect.tsx"
  - "apps/web/src/features/calendar/components/composer/desktop/DesktopDateGroup.tsx"
  - "apps/web/src/features/calendar/components/composer/guests/ComposerGuests.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTimeZone.tsx"
  - "apps/web/src/features/calendar/components/composer/when/DesktopWhen.tsx"
  - "apps/web/src/features/calendar/components/composer/when/WhenTime.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep a grid click that closes a nested picker from starting an event

[#13087](https://github.com/macro-inc/macro/pull/13087), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A popover nested in event details or the event composer is the top layer while it is open, so the outer surface's guard never sees a click on empty grid time and the press reached FullCalendar. With Add guests or Forward invitation open in event details, that click closed the editor and also started a new event draft. With one of the composer's pickers open (date, start or end time, time zone, guests), it closed the picker and the grid's selection replaced the draft with a new event at the clicked time.

Those popovers now cancel the press with `closeMenuWithoutCreatingEvent`, the guard the header and sidebar menus already use. That covers the Add guests / Forward invitation editor and the composer's date picker and guest select. It also covers the When and guests popovers of `DesktopComposer`, a reference composer nothing mounts, so they behave the same if it is mounted again. The time list and time zone list are shared with scheduling and availability, so `DesktopCalendarTime` and `TimezoneSelect` take an optional `onPointerDownOutside` that only the composer passes; their other users are unchanged.

The event details and composer browser fixtures each gain a selectable week (`?grid`) that turns a selection into a new event, as the calendar page does. The tests check that the first click closes only the open editor or picker, that the draft's title, dates and times stay the same, and that only a later click creates an event. Each case fails without its guard.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts`
- `apps/web/src/features/calendar-view/browser-test/fixture.tsx`
- `apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts`
- `apps/web/src/features/calendar/browser-test/composer.tsx`

## Prior art

_not recorded_
