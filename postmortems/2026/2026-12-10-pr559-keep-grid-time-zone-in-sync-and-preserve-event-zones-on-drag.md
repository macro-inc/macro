---
pr: 559
title: "fix(calendar): keep grid time zone in sync and preserve event zones on drag"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/components/date-time-range/clock-format.test.ts"
  - "apps/web/src/components/date-time-range/clock-format.ts"
  - "apps/web/src/features/calendar-time-zone/calendar-time-zone.tsx"
  - "apps/web/src/features/calendar-time-zone/device-time-zone.ts"
  - "apps/web/src/features/calendar-time-zone/views/time-zone-prompt.tsx"
  - "apps/web/src/features/calendar-view/primitives/create-mobile-grid-axis.ts"
  - "apps/web/src/features/calendar/components/CalendarGrid.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/EventContent.tsx"
  - "apps/web/src/features/calendar/components/sessions/SessionBlockContent.tsx"
  - "apps/web/src/features/calendar/types.test.ts"
  - "apps/web/src/features/calendar/types.ts"
  - "apps/web/src/features/calendar/utils/calendar-date.ts"
  - "apps/web/src/features/calendar/utils/event-interaction.ts"
  - "apps/web/src/features/calendar/utils/fullcalendar-time-zone.ts"
  - "apps/web/src/features/calendar/utils/time-format.ts"
  - "postmortems/2026/2026-12-10-pr559-keep-grid-time-zone-in-sync-and-preserve-event-zones-on-drag.md"
severity: user-facing
source: written
---

# fix(calendar): keep grid time zone in sync and preserve event zones on drag

[#559](https://github.com/macro-inc/macro-internal/pull/559).

## Symptom

When a device changed time zones without reloading the calendar tab, event chip labels, the current-time line, and grid row positions fell out of sync, and dragging an event saved it hours away from the row it was dropped on. Separately, dragging any timed event that had no per-event time zone stamped the viewer's device time zone onto the saved event.

## Root cause

`clock-format.ts` cached `Intl.DateTimeFormat` instances by options and locale alone, freezing the default time zone V8 resolved at first construction. At the same time, `CalendarGrid` left FullCalendar on `timeZone: 'local'` without tracking `createDeviceTimeZone()` (which did not listen for `timezonechange`) or providing a `NamedTimeZoneImpl` plugin, so FullCalendar neither re-projected existing `EventInstance` markers nor reset its now-indicator manager when the device zone changed mid-session, while `eventDrop` converted the dropped row in the new runtime zone. In `event-interaction.ts`, `calendarEventTimeFromFullCalendar` fell back to `Intl.DateTimeFormat().resolvedOptions().timeZone` whenever `original.timeZone` was `undefined`, overwriting zoneless events with the device's zone.

## Fix

`clock-format.ts` now keys cached formatters by locale and effective IANA time zone, invalidates its default device zone on `timezonechange`, `focus`, `visibilitychange`, and offset shifts, and checks compact on-the-hour minutes in the formatted zone. `createDeviceTimeZone()` listens for `timezonechange` in `device-time-zone.ts`, and `CalendarGrid` passes that reactive zone to FullCalendar with an `Intl.DateTimeFormat`-backed `NamedTimeZoneImpl` plugin (`intlTimeZonePlugin`) as well as to chip labels, session blocks, due markers, multi-day splitting, and the current-time axis label. `calendarEventTimeFromFullCalendar` preserves `original.timeZone` when present, omits `timeZone` when `original.timeZone` is `undefined`, and uses FullCalendar's zoned `startStr`/`endStr` for all-day drops.

## How it was found

Automated browser verification where a headless session's emulated time zone changed without reloading between creating and dragging an event, together with inspection of the drag mutation payload.

## Prevention

Unit tests in `clock-format.test.ts`, `types.test.ts`, and `CalendarGrid.test.tsx` cover mid-session device time zone transitions without a reload (verifying FullCalendar's `timeZone`, event row placement, chip time ranges, current-time indicator text, and real pointer drag-and-drop timestamps), half-hour time zones, DST boundary offsets, zoneless events staying zoneless on drag, and events in a third time zone preserving their own zone on drag.

## Prior art

- [#13762](https://github.com/macro-inc/macro/pull/13762): carried `event.time.timeZone` onto grid occurrences in `mapCalendarOccurrence` so grid readers can distinguish zoned events from zoneless ones.
- [#13451](https://github.com/macro-inc/macro/pull/13451): reading FullCalendar's zoned `Date` values through runtime-local `Date` helpers shifts dates when FullCalendar's zone differs from the runtime's.
- [#13779](https://github.com/macro-inc/macro/pull/13779): calendar surfaces that cache or hold an initial time zone drift when the active zone changes later in the session.
- [#13815](https://github.com/macro-inc/macro/pull/13815): wall-clock calculations must resolve against an explicit IANA zone rather than `Date` getters in the device runtime.
- [#427](https://github.com/macro-inc/macro-internal/pull/427): an event's stored `timeZone` belongs to the event rather than every viewer who interacts with it.
