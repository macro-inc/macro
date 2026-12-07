---
pr: 14432
title: "fix(calendar): keep a new event's chip in place until it is created"
date: 2026-12-07
area: "calendar"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar/browser-test/grid.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/grid.tsx"
  - "apps/web/src/features/calendar/components/CalendarEmbed.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/hooks/use-creating-event-ids.test.ts"
  - "apps/web/src/features/calendar/hooks/use-creating-event-ids.ts"
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-07-pr14432-keep-a-new-event-s-chip-in-place-until-it-is-created.md"
severity: user-facing
source: written
---

# fix(calendar): keep a new event's chip in place until it is created

[#14432](https://github.com/macro-inc/macro/pull/14432), merged 2026-12-07.

## Symptom

Dragging or resizing an event right after creating it did nothing: the chip
snapped back to where it was created, with a "Failed to update event" toast
saying the event was still being created.

## Root cause

A new event's chip shows under a local id as soon as its create is sent or
queued, and the grid made it draggable and resizable like any event the viewer
can edit: `canEditCalendarEventTime` looks only at the event. A move addressed
to a local id is refused by `withServerEventId` until the create lands, because
the server never issued that id, so a drop in that window always failed.

## Fix

The calendar page works out which of its events are still being created
(`useCreatingEventIds`) and passes them to the grid as `immovableEventIds`;
the grid makes those chips neither draggable nor resizable. The hook reads
`trackCalendarEventCreating`, a tracked form of `isCalendarEventCreating`
backed by a signal that changes whenever a create starts, lands or fails, so a
chip becomes movable as soon as its create lands, on the REST and the queued
path alike. A create normally lands as it is answered; a queued create answered
without its event lands once the cache can be read for its server id, and its
chip stays in place until then, since a move would still be refused. On the
queued path the chip keeps its local id after
landing, so only the signal tells it. The set changes only when one of the
page's own events starts or stops being created, so other pages are not
redrawn.

## How it was found

Reproduced on dev by holding the create's request and dragging the new chip;
the drop sent no write and showed the refusal toast. Without the hold it
failed only when the drop came before the create was answered.

## Prevention

`grid.browser.e2e.ts` creates an event through the real mutation with its
create held, checks the chip can be neither dragged nor resized and that a
drag fires no move, then answers the create and checks the same drag moves
it; it failed before the fix on the chip's draggable class.
`use-creating-event-ids.test.ts` checks a chip that keeps its local id is
freed by the landing alone (it fails without the tracked read) and that
another page's create leaves a page's set alone.

## Prior art

- [#13777](https://github.com/macro-inc/macro/pull/13777) gave REST creates a local id that refuses writes until it lands; its test covered delete, not drag or resize.
- [#13764](https://github.com/macro-inc/macro/pull/13764) and [#13733](https://github.com/macro-inc/macro/pull/13733) show the new chip before the create lands and swap its id on landing, which opened the window; editability has to follow that state, not the first render.
- [#12053](https://github.com/macro-inc/macro/pull/12053) closes the dialog once the save is queued, which puts the chip under the pointer while the create is out.
- [#8557](https://github.com/macro-inc/macro/pull/8557) and [#8627](https://github.com/macro-inc/macro/pull/8627) gated the grid's editability on what the viewer may change; this gates it on whether the event exists on the server yet.
