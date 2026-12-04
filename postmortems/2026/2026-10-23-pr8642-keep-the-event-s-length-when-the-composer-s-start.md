---
pr: 8642
title: "fix(calendar): keep the event's length when the composer's start moves"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventForm.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the event's length when the composer's start moves

[#8642](https://github.com/macro-inc/macro/pull/8642), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

In the persona walkthrough on dev, moving an event's start in the composer left the end where it was, so moving the start past the end showed "End time must be after the start time." Google Calendar keeps the event's length and moves the end with the start.

## Fix

- `moveTimedRange` in `event-form-model.ts` moves a timed range's end with its start, keeping the length in minutes. It mirrors `moveAllDayRange`, which already did this for all-day dates. A range with no positive length keeps its end.
- The form controller gets `setEnd`, which the end field now calls. Until the end has been picked in this edit, `setStart` carries it along, for timed and all-day events alike. After that, the end stays where the user put it, and a start past it shows the existing end-before-start error.
- The "end picked" mark resets whenever both times are rewritten: toggling All day, resetting locked details after a refused save, or replacing the form from outside.
- The calendar agent guide describes the behavior.

Before this change, the all-day path moved the end even after it had been picked. It now follows the same rule as timed events, so the two don't behave differently in one composer.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/EventForm.test.tsx`
- `apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts`

## Prior art

_not recorded_
