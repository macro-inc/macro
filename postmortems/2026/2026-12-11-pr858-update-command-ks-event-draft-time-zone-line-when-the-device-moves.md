---
pr: 858
title: "fix(calendar): update Command K's event draft time zone line when the device moves"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/universal-input/views/calendar-draft.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-11-pr858-update-command-ks-event-draft-time-zone-line-when-the-device-moves.md"
severity: user-facing
source: written
---

# fix(calendar): update Command K's event draft time zone line when the device moves

[#858](https://github.com/macro-inc/macro-internal/pull/858).

## Symptom

After the device's time zone changed, Command K's event draft kept its time
zone line as it was: it named the place when the event's zone had become
the device's, or left it out when it no longer was.

## Root cause

`calendar-draft.tsx` passed `deviceTimeZone()`, a one-time `Intl` read, to
`composerTimeZoneLabel` inside JSX that re-runs only when the event's zone or
the flag changes. #814 added the device zone to this line but used the
one-shot read here while moving the composer's zone control onto the
reactive `createDeviceTimeZone`.

## Fix

The draft reads the device's zone from `createDeviceTimeZone`, which re-reads
it on `timezonechange`, focus and visibility changes, as the composer's zone
control does.

## How it was found

Reported after #814 shipped; confirmed by reading the code.

## Prevention

None added. The fix is a one-line switch to the reactive source the other
zone controls already use; a test would have to mount the Command K view,
which the web testing rules rule out. A repo rule against `deviceTimeZone()`
in views would also flag its legitimate one-time defaults.

## Prior art

- macro-internal#814 moved the composer's zone control onto
  `createDeviceTimeZone` and left this line on the one-shot read.
- macro-internal#559 made `createDeviceTimeZone` follow `timezonechange`:
  consumers must take the reactive accessor.
- macro#13779 found the draft keeping its own zone sources apart from the
  composer's; it drifts unless it shares them.
- macro#12769: a zone read once at setup goes stale when it changes later.
