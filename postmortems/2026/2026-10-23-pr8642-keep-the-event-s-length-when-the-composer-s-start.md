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
source: enriched
---

# fix(calendar): keep the event's length when the composer's start moves

[#8642](https://github.com/macro-inc/macro/pull/8642), merged 2026-10-23.

## Symptom

Moving an event's start in the composer could leave the end behind and display an end-before-start error.

## Root cause

`setStart` did not preserve duration for timed ranges and did not distinguish an untouched end from one the user had explicitly set.

## Fix

`event-form-model.ts` adds `moveTimedRange`. The controller preserves duration for timed and all-day events until `setEnd` is called, then keeps the chosen end and applies existing validation.

## How it was found

A walkthrough reproduced the error by moving the start past the end.

## Prevention

`apps/web/src/features/calendar/components/composer/EventForm.test.tsx` and `create-calendar-event-form-controller.test.ts` cover start and end edits.

## Prior art

None found.
