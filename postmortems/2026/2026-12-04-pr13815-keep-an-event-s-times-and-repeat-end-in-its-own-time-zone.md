---
pr: 13815
title: "fix(calendar): keep an event's times and repeat end in its own time zone"
date: 2026-12-04
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/calendar/components/composer/event-form-model.ts"
  - "apps/web/src/features/calendar/components/composer/create-calendar-event-form-controller.ts"
  - "apps/web/src/features/calendar/primitives/composer-time-zone.ts"
  - "apps/web/src/features/calendar/primitives/create-calendar-composer-setup.ts"
severity: user-facing
source: written
---

# fix(calendar): keep an event's times and repeat end in its own time zone

[#13815](https://github.com/macro-inc/macro/pull/13815), merged YYYY-MM-DD.

## Symptom

On a device in another time zone than the event's (a new event starts in the
person's own zone), a repeat set to end on a date stopped at the end of that
day on the device's clock, which can be a day early or late in the event's
zone. The form also refused a valid time when the device's zone skipped it
for daylight saving but the event's zone did not ("End time must be after the
start time"), and warned about inviting guests to a past event by the device's
clock.

## Root cause

The composer's clock fields are written in its time zone, but the event form
under it parsed them with `new Date(clock)`, which reads them in the device's
zone: `dateRangeError`, `buildEventTime` (and so `canSave`) and
`eventHasEnded`. Only submission converted them in the composer's zone. A
custom rule the form built wrote its `UNTIL` in the device's zone too (the form
had a rule zone only when its host passed one, as an agent's draft does), and
the composer rewrote it only when the person changed the zone
(`timeZoneChanged`), so a draft that opened in another zone (#12769) kept the
device's end of day.

## Fix

The form takes the composer's zone (`clockTimeZone`) and reads its clock times
there through the same zoned parse submission uses (`clockInstantIn`), so a
time the device skips saves and one the event's zone skips is refused with the
zone message. A rule the form builds ends on a day in that zone unless its host
names another rule zone; a rule left as it was keeps its `UNTIL` as stored.

## How it was found

Code reading while fixing the agent's and Command K's event drafts (#13779).

## Prevention

`create-calendar-event-form-controller.test.ts` checks a time the device skips,
one the event's zone skips and the past-event warning with the clock in another
zone than the device's; `EventComposerSplit.test.tsx` saves a custom repeat
ending on a date from a draft that moved into the person's zone. All four fail
without the fix.

## Prior art

- [#13779](https://github.com/macro-inc/macro/pull/13779): the agent card writes an edited rule's end date in the event's zone (`clockInRecurrenceTimeZone`); this gives the standalone composer the same rule-zone path, from the composer's zone.
- [#12769](https://github.com/macro-inc/macro/pull/12769): new events began starting in the person's zone, which left the end date and the range check on the device's clock.
- [#13709](https://github.com/macro-inc/macro/pull/13709): rules and dates read in different zones contradict each other.
- 825beb578aa (in #13779): a device clock in a repeated daylight-saving hour names the earlier moment; the cure there was also to stop reading clock strings in the device's zone.
