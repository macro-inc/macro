---
pr: 13510
title: "fix(search): show a calendar event's own date in phone search rows"
date: 2026-12-04
area: "search"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/entity/browser-test/search-snippet.browser.e2e.ts"
  - "apps/web/src/features/entity/browser-test/search-snippet.tsx"
  - "apps/web/src/features/entity/composed/list-entity/calendar.test.tsx"
  - "apps/web/src/features/entity/composed/list-entity/calendar.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-layout.tsx"
severity: user-facing
source: written
---

# fix(search): show a calendar event's own date in phone search rows

[#13510](https://github.com/macro-inc/macro/pull/13510), merged YYYY-MM-DD.

## Symptom

On a phone, a calendar event in Search showed a date that had nothing to
do with when the event happens: the time it last synced.

## Root cause

Phone Search lists full-text results in the standard narrow row.
`NarrowLayout` had no calendar case, so it fell back to `EntityTimestamp`,
which shows `sortTs` or `updatedAt`, the event's last sync. The wide and
single-line rows already showed `CalendarStamp`. Separately, the stamp's
`Intl.DateTimeFormat`s were built once at module load and keep the zone
they were made in, so a device that changed zone kept the old zone's day.

## Fix

`NarrowLayout` shows `CalendarStamp` for calendar events, as the wide and
single-line rows do. The stamp's formatters are fixed to UTC and given the
local wall-clock time, so the date follows the device's current zone
without a formatter per row.

## How it was found

Using Search on a phone; reproduced on the PR preview with the browser
in a UTC-negative and a UTC-positive zone.

## Prevention

`calendar.test.tsx` covers timed, near-midnight, all-day and multi-day
events in both zones. `search-snippet.browser.e2e.ts` renders event rows
in every layout on phone and desktop and fails when a row shows anything
but the event's date.

## Prior art

- [#2238](https://github.com/macro-inc/macro/pull/2238) made `EntityTimestamp` prefer `sortTs`; for an entity whose own time is not its sort time, a row needs its own stamp, as calendar rows already had in wide layouts.
