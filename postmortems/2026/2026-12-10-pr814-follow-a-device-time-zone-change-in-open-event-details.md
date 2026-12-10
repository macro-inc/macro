---
pr: 814
title: "fix(calendar): follow a device time zone change in open event details and composers"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/calendar-team/components/team-event-details.tsx"
  - "apps/web/src/features/calendar-time-zone/core/time-zone.ts"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerTimeZone.tsx"
  - "apps/web/src/features/calendar/components/composer/rows/composer-summary-text.ts"
  - "apps/web/src/features/calendar/primitives/composer-time-zone.test.ts"
  - "apps/web/src/features/calendar/primitives/composer-time-zone.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-zone-follow.test.ts"
  - "apps/web/src/features/calendar/primitives/create-composer-zone-follow.ts"
  - "apps/web/src/features/calendar/views/composer/create-standalone-composer-setup.ts"
  - "apps/web/src/features/calendar/views/composer/mobile/MobileComposerTimeZone.tsx"
  - "apps/web/src/features/universal-input/views/calendar-draft.tsx"
  - "postmortems/2026/2026-12-10-pr814-follow-a-device-time-zone-change-in-open-event-details.md"
severity: user-facing
source: written
---

# fix(calendar): follow a device time zone change in open event details and composers

[#814](https://github.com/macro-inc/macro-internal/pull/814).

## Symptom

With an event's details card open, the device's time zone changed. Once the
tab regained focus the grid moved the event to the new zone's times, but the
card kept the old zone's times until it was closed and reopened. An open
composer kept the zone it opened in.

## Root cause

The card's schedule, original time zone line and repeat description are
memos whose only dependencies are the event and the time format, and a
teammate's event card computes its schedule the same way. They
format against the device zone implicitly, so nothing re-ran them when the
zone changed. The composer chose its zone once at setup.

## Fix

The card's memos, and a teammate's event card's schedule, read the device
zone signal the grid uses (`createDeviceTimeZone`), so they re-run when it
changes. An open composer the person hasn't changed moves to the zone it
would open in now (their own zone for a new event, the device's for an
edit) when the device's zone or their own changes, keeping its moments:
read in the zone the draft is written in, then written in the new one,
with the form baseline reset so it stays untouched. It waits while a picker
or save is busy, and a changed draft keeps its zone. The composer's zone
label tracks the device zone too, so it names the place once they differ
(and no longer repeats an abbreviation that is the place, as in UTC (UTC)).
The late time zone seeding shares the move, so it also reads the draft in
its own zone rather than the device's.

## How it was found

A dev check of the grid's time zone fix, switching the device zone with a
card open.

## Prevention

`create-composer-zone-follow.test.ts` covers when an open composer moves
(device or own zone change, busy, changed drafts), and
`composer-time-zone.test.ts` covers reading the draft in its own zone after
the device has moved. The cards have no unit test (feature views are not
mounted in unit tests); they were checked in a browser with an emulated
zone change.

## Prior art

- #559: the grid and the clock formatter cache followed the device zone; the
  card and composer were left reading it once.
- macro-inc/macro#12769: a zone that loads late seeds an untouched new draft,
  keeping its moments; this applies the same rule to a device zone change.
- macro-inc/macro#13779: every reader of the active zone has to move onto
  one reactive source.
- macro-inc/macro#13815: the composer's clock fields parse in its own zone,
  so re-zoning rewrites them in the same batch as the zone.
