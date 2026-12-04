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
source: enriched
---

# fix(calendar): allow all-day out-of-office events

[#6474](https://github.com/macro-inc/macro/pull/6474), merged 2026-09-16.

## Symptom

The event composer disabled All day for out-of-office events.

## Root cause

The provider rejects date-based out-of-office creates, so `EventForm` blocked the toggle and the controller reset it when switching event kind.

## Fix

Allow the toggle and serialize all-day out-of-office events as timed local-midnight spans in `event-form-model.ts`. Treat matching spans as all-day when reopening the editor.

## How it was found

A user reported the disabled toggle.

## Prevention

Test time mapping and round trips in `event-form-model.test.ts` and switching event kind in `create-calendar-event-form-controller.test.ts`.

## Prior art

None found.
