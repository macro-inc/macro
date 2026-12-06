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
source: enriched
---

# fix(calendar): keep a grid click that closes a nested picker from starting an event

[#13087](https://github.com/macro-inc/macro/pull/13087), merged 2026-12-02.

## Symptom

Clicking empty Calendar grid time to dismiss a nested picker could also start a new
event or replace the open draft.

## Root cause

The nested popover was the top layer, so the outer calendar guard did not intercept the
pointer press before FullCalendar processed it.

## Fix

`EventGuests.tsx` and the calendar composer pickers use `closeMenuWithoutCreatingEvent`
on outside presses. `apps/web/src/components/date-time-range/DesktopCalendarTime.tsx`
and `components/timezone-select/TimezoneSelect.tsx` let the composer pass the guard.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/browser-test/event-details.browser.e2e.ts` and
`apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts` cover dismissing a
picker without replacing the draft and selecting grid time afterward.

## Prior art

None found.
