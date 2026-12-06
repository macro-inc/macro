---
pr: 13821
title: "fix(calendar): keep a moved event's length in its own time zone"
date: 2026-12-04
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/date-time-range/time-range.ts"
  - "apps/web/src/components/date-time-range/time-range.test.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.test.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-when.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-when.test.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(calendar): keep a moved event's length in its own time zone

[#13821](https://github.com/macro-inc/macro/pull/13821), merged YYYY-MM-DD.

## Symptom

In an event composer whose time zone isn't the device's (a new event starts in
the person's own zone), moving the start, by typing it or turning its wheel,
could change the event's length. If the event spanned a daylight-saving change
on the device's clock but not in its own zone, it grew or shrank. A 2.5-hour
New York event on a London device on the day London's clocks went forward
became 1.5 hours when its start moved to the next day. The end wheel's
shortest allowed event was counted on the device's clock too, so turning the
end just after a start the device's clocks skip pushed the end an hour out.

## Root cause

`moveTimedRange`, the shared helper that carries the end along with the start,
measured the length with `parseISO`, which reads the composer's clock times on
the device's clock, and the When model added its wheel step to the start the
same way. The composer writes them in its own zone (#12769), so the
helper measured another span than the one the person sees.

## Fix

`moveTimedRange` takes the zone its values are written in and measures the
length and places the new end there, through a new `addClockMinutes` that
counts minutes in that zone; the end wheel's shortest event uses it too. In
the hour a zone repeats when its clocks go back, a clock time reads as its
first pass, so a result in the second pass is counted on the clock face
instead and never lands before the start. The event form's `setStart` passes the
form's clock zone (`clockTimeZone`, from #13815), and the composer's When model
passes the composer's zone for its wheels. Without a zone the helper reads the
device's clock, as before.

## How it was found

An independent review of #13815, which moved the form's other clock reads into
the composer's zone.

## Prevention

`time-range.test.ts` moves a New York range on a London device across
London's change and across New York's own; the event form controller test
moves the start with the clock in New York; `create-composer-when.test.ts`
turns the start wheel, and the end wheel just after a start London skips and
in the hour New York repeats, of a range in New York on a London device. All
of them fail without the fix.

## Prior art

- [#8642](https://github.com/macro-inc/macro/pull/8642): introduced `moveTimedRange` and the rule that a start change keeps the length until an end is chosen, with no zone handling; that rule is kept.
- [#12769](https://github.com/macro-inc/macro/pull/12769): a new event opens in the person's zone, which put the composer's clock times in another zone than the device's.
- [#13815](https://github.com/macro-inc/macro/pull/13815): the form's range check, event time, past-event warning and repeat end moved to the composer's zone; this was the one device-zone calculation left.
- [#11981](https://github.com/macro-inc/macro/pull/11981): the task start/due picker reused a duration in the wrong unit; measure a length in what the values mean.
