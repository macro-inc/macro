---
pr: 13492
title: "fix(calendar): stop rebuilding every event chip while the cache backfills"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/hooks/use-calendar-tasks.ts"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.test.tsx"
  - "apps/web/src/features/calendar/hooks/use-team-ooo.ts"
  - "apps/web/src/features/calendar/primitives/create-tasks-due-in-range.test.ts"
  - "apps/web/src/features/calendar/primitives/create-tasks-due-in-range.ts"
  - "apps/web/src/lib/queries/calendar/calendars.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/occurrences.ts"
  - "apps/web/src/lib/queries/calendar/tests/cache-notices.test.tsx"
severity: user-facing
source: written
---

# fix(calendar): stop rebuilding every event chip while the cache backfills

[#13492](https://github.com/macro-inc/macro/pull/13492), merged 2026-12-04.

## Symptom

On a fresh cache, an open calendar rebuilt every event chip several times a second for as long as the background backfills ran, and input stalled for most of that time.

## Root cause

Four sources handed the grid a new result with nothing new to show. The week reads and the calendar list subscribed to every cache hydration, so each Soup, email or contacts backfill page made every shown week read again. solid-query turns off structural sharing, so an equal week read still reached readers as a new object. Task due flags were rebuilt on every Soup cache change, and the team out-of-office overlay on every poll, each as a new array. Both fed FullCalendar's `events` option or the `eventsById` map every chip reads, so FullCalendar redrew every chip.

## Fix

The calendar subscriptions skip hydrations (`CALENDAR_CACHE_CHANGES`). The occurrences read returns the data the query already holds when the new answer deep-equals it. The due flags (`createTasksDueInRange`) and the overlay memo keep their list while a new one deep-equals it. All four fixes are in calendar code; the cache engine and Soup are unchanged.

## How it was found

A performance task. An in-page counter of removed chips and long animation frames on dev, then logpoints on the memos feeding the grid, showed each source.

## Prevention

Tests in `cache-notices.test.tsx`, `create-tasks-due-in-range.test.ts` and `use-team-ooo.test.tsx` fail when an unchanged reread, task list or overlay wakes the grid's readers again.

## Prior art

- [#8942](https://github.com/macro-inc/macro/pull/8942) postmortems/2026/2026-10-28-pr8942-keep-calendar-picker-rows-across-calendar-list.md: a polled calendar list returned new objects for unchanged calendars and remounted the picker's rows; fixed with `reconcile: 'id'`.
