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
source: backfilled
---

# fix(calendar): show a weekly rule without weekdays on the start's weekday

[#8663](https://github.com/macro-inc/macro/pull/8663), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Editing an event whose rule is `RRULE:FREQ=WEEKLY;COUNT=3` opened the composer's Repeats pill on Custom with the builder's Repeat on row showing no weekday, although the event repeats every Saturday. A weekly rule without `BYDAY` repeats on the start's weekday (RFC 5545), but the composer read it as having no days, so even a plain `RRULE:FREQ=WEEKLY` missed the "Weekly on …" preset and opened as Custom. Found on dev on October 23 while verifying #8644.

## Fix

- **Read the implied weekday.** `recurrenceConfigFor` (`features/calendar/components/composer/event-form-model.ts`) fills a weekly rule's empty `byDay` with the start's weekday. The weekday is taken in the zone the recurrence is expressed in, as the preset list already does (`startForRecurrence`); `recurrenceChoiceFor` now reads the start the same way, so the preset match and the presets on screen agree. A plain `FREQ=WEEKLY` opens on `Weekly on <day>`, and one with an end opens Custom with that day selected.
- **An end stays Custom.** Every preset in `recurrencePresetsFor` repeats forever, so the Repeats list has no preset-with-an-end state for a rule with `COUNT` or `UNTIL` to open on, and such a rule keeps opening the custom editor, as any rule with an end already did.
- **Untouched rules are still saved as written.** The composer keeps the stored lines whenever the edited rule equals the stored one (so a reminder-only save sends no `recurrenceLines`). That comparison now reads the stored rule at the current start. Moving the start of a plain weekly event to another day keeps `FREQ=WEEKLY`, which follows the start like the preset. A custom rule whose chips still show the old day is written with that day spelled out, so the series repeats where the editor said it would.
- `docs/agent-guide/calendar.md` describes both readings.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts`

## Prior art

_not recorded_
