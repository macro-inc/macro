---
pr: 8663
title: "fix(calendar): show a weekly rule without weekdays on the start's weekday"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): show a weekly rule without weekdays on the start's weekday

[#8663](https://github.com/macro-inc/macro/pull/8663), merged 2026-10-23.

## Symptom

Editing a weekly event with no explicit weekday could show a Custom rule with no day selected.

## Root cause

`recurrenceConfigFor` left an omitted weekly `BYDAY` empty instead of inferring the start's weekday in the recurrence time zone.

## Fix

`event-form-model.ts` fills the implied weekday using the event start in the recurrence zone. `recurrenceChoiceFor` uses the same start when matching presets, and bounded rules still use Custom.

## How it was found

The issue was found in development while verifying #8644.

## Prevention

`apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts` adds coverage for weekly rules with implied weekdays.

## Prior art

None found.
