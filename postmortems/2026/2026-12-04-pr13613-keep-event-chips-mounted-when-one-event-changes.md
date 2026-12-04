---
pr: 13613
title: "fix(calendar): keep event chips mounted when one event in the week changes"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/components/CalendarGrid.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/core/keep-unchanged-events.test.ts"
  - "apps/web/src/features/calendar/core/keep-unchanged-events.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-occurrence-data.ts"
  - "apps/web/src/lib/fullcalendar-solid/FullCalendar.tsx"
  - "apps/web/vitest.config.ts"
severity: user-facing
source: written
---

# fix(calendar): keep event chips mounted when one event in the week changes

[#13613](https://github.com/macro-inc/macro/pull/13613), merged 2026-12-04.

## Symptom

Each time one event in the shown week was created, renamed or deleted, including by a live update from elsewhere, the calendar rebuilt every event chip and blocked input for a quarter of a second to about a second on a busy week.

## Root cause

FullCalendar reparses every event when its `events` option changes, keeps each harness element, and re-reports every chip's custom content with a new `EventImpl` in its render props. The Solid connector's rendering manager answered each re-report by running the content generator again (`setRendering` on a signal with `equals: false`), so Solid built new DOM for every chip. The grid's event content generator also read its render props, event and selection in its own body, and the occurrence data mapped every answer's events to new objects, so nothing downstream could tell an unchanged chip from a changed one.

## Fix

The connector runs a generator once per mounted piece of content and passes it live render props (`mergeProps` over the current rendering), so JSX and components that read them update in place; a read in the generator's own body still reruns it. The grid's event content is a component that reads its render props, event, task flag and selection through memos and JSX. The occurrence data keeps each event equal to the one it held under the same id as that earlier object (`keepUnchangedEvents`), so an unchanged chip has nothing to update. The page's check that closes details on a deleted event used to rerun on every answer because the event map was always new; it now tracks whether the answer is authoritative, so an answer that only finishes a sync still runs it.

## How it was found

The dev measurement after #13492: an in-page counter of removed chips and long animation frames showed every chip removed and about 0.9 s of blocked input per real change. A probe on dev then showed every FullCalendar harness kept while every chip's content was replaced.

## Prevention

`CalendarGrid.test.tsx` mounts a week of chips and fails when renaming one event, or adding one and selecting another, replaces any chip's DOM. `keep-unchanged-events.test.ts` covers the identity rules.

## Prior art

- [#13492](https://github.com/macro-inc/macro/pull/13492) postmortems/2026/2026-12-04-pr13492-stop-rebuilding-every-event-chip-while-the-cache.md: stopped equal reads, task flags and the out-of-office overlay from handing the grid new data; a real change still rebuilt every chip in the connector.
- [#7266](https://github.com/macro-inc/macro/pull/7266): the connector resets only changed options and keeps content metadata stable, but still reran the generator for every re-reported rendering.
- [#8942](https://github.com/macro-inc/macro/pull/8942) postmortems/2026/2026-10-28-pr8942-keep-calendar-picker-rows-across-calendar-list.md: solid-query shares no structure between answers, so unchanged rows need their identity kept or they remount.
- [#12247](https://github.com/macro-inc/macro/pull/12247): off-screen grid pages reuse DOM by key; only the settled page runs FullCalendar, so only it paid this cost.
- [#6256](https://github.com/macro-inc/macro/pull/6256) postmortems/2026/2026-09-08-pr6256-fold-an-event-s-calendar-copies-into-one-chip.md: each chip's event is folded from its calendar copies in the occurrence mapping, which the identity check compares after folding.
