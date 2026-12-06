---
pr: 13722
title: "fix(calendar): keep a delete confirmation open while the calendar redraws the event"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
severity: user-facing
source: written
---

# fix(calendar): keep a delete confirmation open while the calendar redraws the event

[#13722](https://github.com/macro-inc/macro/pull/13722), merged 2026-12-04.

## Symptom

On desktop, the "Delete …?" confirmation from an event's card sometimes closed
by itself before it could be pressed. The card stayed open and the event stayed
on the calendar. It happened when another tab or device changed the calendar
while the confirmation was open.

## Root cause

The desktop card in `SelectedEventDetails` was rendered inside
`<Show keyed when={popoverSelection()}>`, and `popoverSelection` was a new
`{ anchor, eventId }` object whenever either changed. A reread after another
change makes FullCalendar draw the open event's chip again; the grid then
re-anchors the selection to the new chip (`reanchor` in
`createCalendarEventSelection`, from `onSelectedEventMount`). The new key
remounted `EventDetailsPopover`, and the confirmation it had opened through
`useImperativeDialog` was disposed with its owner. The phone drawer was
already keyed on the event alone, so only desktop lost it.

## Fix

Key the desktop card on the event id and pass the anchor through a non-keyed
`<Show>` as a live prop. The card's placement reads the anchor reactively
(Kobalte's popper effect measures it through `getAnchorRect`), so the card
moves to the new chip in place. The editor's return focus and the focus
restore on close read the current anchor when they run.

## How it was found

Dev verification of the calendar delete flicker fix. Deletes made while a
change from a second tab was landing lost their confirmation; the dialog's
disposal traced back to the card's key.

## Prevention

Tests in `SelectedEventDetails.test.tsx` draw the open event again on a new
chip: the confirmation stays open and can still delete (desktop and phone),
and the desktop card is the same element at the new chip's position and
returns focus to that chip on close. Both fail on the old key.

## Prior art

- [#13335](https://github.com/macro-inc/macro/pull/13335) `postmortems/2026/2026-12-03-pr13335-keep-a-reply-box-open-on-your-sent-reply-while.md`: a card keyed on a value that changed under it (optimistic vs server id) remounted and lost its open composer; same root cause.
- [#8873](https://github.com/macro-inc/macro/pull/8873): a late section re-ran this popover's placement and moved it; placement is reactive, so changing the anchor in place re-places the card.
