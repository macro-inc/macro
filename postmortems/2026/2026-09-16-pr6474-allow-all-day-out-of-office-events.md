---
pr: 6474
title: "fix(calendar): allow all-day out-of-office events"
date: 2026-09-16
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventForm.tsx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.test.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): allow all-day out-of-office events

[#6474](https://github.com/macro-inc/macro/pull/6474), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The change is contained to the composer model — no backend change, since `validate_out_of_office_create` already requires a timed range and a full-day timed span satisfies it:

- **`buildEventTime`**: an all-day OOO save serializes to a timed range covering whole local days (`00:00` → next-day `00:00` in the user's timezone) instead of an `allDay`/`date` payload. Regular all-day events are untouched.
- **`setEventKind`**: switching an event to OOO now preserves its all-day choice rather than forcing timed.
- **`EventForm`**: the toggle is enabled for OOO (only the generic disabled-fields guard remains).
- **`calendarEventToEditorInitialValues`**: a full-day timed OOO read back from the provider is shown as all-day again, so opening one for edit round-trips the original choice. A genuinely timed OOO (not midnight-to-midnight local) stays timed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts`
- `apps/web/src/features/calendar/components/composer/event-form-model.test.ts`

## Prior art

_not recorded_
