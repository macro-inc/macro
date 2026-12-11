---
pr: 857
title: "fix(calendar): word an edited series' repeat in your device's days"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/components/composer/recurrence/ComposerRecurrence.tsx"
  - "apps/web/src/features/calendar/components/composer/recurrence/CustomRecurrenceDialog.tsx"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer-setup.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.test.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-metadata.ts"
  - "apps/web/src/features/calendar/primitives/create-custom-recurrence.ts"
  - "apps/web/src/features/calendar/utils/recurrence.test.ts"
  - "apps/web/src/features/calendar/utils/recurrence.ts"
  - "apps/web/src/features/calendar/views/composer/create-standalone-composer-setup.ts"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerRecurrence.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-11-pr857-word-an-edited-series-repeat-in-your-devices-days.md"
severity: user-facing
source: written
---

# fix(calendar): word an edited series' repeat in your device's days

[#857](https://github.com/macro-inc/macro-internal/pull/857).

## Symptom

Editing a timed series whose own time zone puts its occurrences on another
day than the device's (Thursdays at 22:00 in New York, opened in UTC where
they fall on Fridays) showed its repeat as Custom. Choosing "Weekly on
Friday" saved `BYDAY=FR` in New York, moving the series a day.

## Root cause

`createEventEditorState` built its presets from the composer's start, which
is in the device's zone since the composer opens edits on the device's
clock, and matched them against the stored rule, whose weekdays count in the
event's zone. The calendar composer passed no recurrence zone, so nothing
converted between the two: the match failed, and a preset's device-zone
weekday was saved as the event zone's.

## Fix

The standalone composer passes the event's zone and the day shift event
details word the rule with (`readerDayShift`, read at the occurrence's
original slot), now read against the composer's clock. The form shows
presets and custom day chips in that clock's days and converts the weekdays
back only while a save keeps the series' time and the composer keeps its
zone: a save that moves the time or follows a picked zone puts the series in
the composer's zone, where the shown days are already right. An untouched
rule is still saved as written. A monthly nth weekday, every rule when the
shift changes over the year, and the unchanged month-day option stay in the
event's days with its zone named, as event details do.

## How it was found

Reproduced on dev with a weekly New York series opened on a UTC device.

## Prevention

Controller tests cover every preset and the custom day chips with the device
ahead of and behind the event's zone, an untouched save, the Friday preset
saving `BYDAY=TH`, moved times, an all-day switch, a composer clock left
behind by the device, and a shift that changes over the year; they fail
without the fix.

## Prior art

- macro#13815 gave the form the composer's zone for clock times and repeat
  ends; weekdays were left in the device's days.
- macro#13709 added the reader-day wording to event details; the composer
  now reuses its shift and its zone-named fallback.
- macro#13762 found occurrences with no zone of their own; without one the
  composer keeps the rule as written.
- macro#8663 inferred a weekly rule's missing weekday in the recurrence zone;
  the presets it matched against stayed in the device's.
