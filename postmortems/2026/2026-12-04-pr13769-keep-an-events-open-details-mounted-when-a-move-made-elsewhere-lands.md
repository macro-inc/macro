---
pr: 13769
title: "fix(calendar): keep an event's open details mounted when a move made elsewhere lands"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar-view/views/SelectedCalendarEvent.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaWindowList.tsx"
  - "apps/web/src/features/calendar-view/browser-test/fixture.tsx"
  - "apps/web/src/features/calendar-view/browser-test/preview-adapters.tsx"
  - "apps/web/src/features/calendar-view/browser-test/moved-elsewhere.browser.e2e.ts"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarViewContext.test.tsx"
severity: user-facing
source: written
---

# fix(calendar): keep an event's open details mounted when a move made elsewhere lands

[#13769](https://github.com/macro-inc/macro/pull/13769).

## Symptom

With an event's details open and its delete confirmation showing, a move of the event made in another tab closed the confirmation when it landed, 8–13 s later on dev. Focus dropped to the page. The desktop card and the phone drawer did follow the event to its new time, but each was a new element.

## Root cause

#13754 made the details follow a move made elsewhere through `land`, and its postmortem said the card stays mounted because #13722 keys it on the event id. That id is the occurrence's (`[eventId, occurrenceKey]`), and a standalone event's occurrence key is its start, so the move changes it. Three keyed blocks used it: `SelectedCalendarEvent`'s wrapper, and the popover's and drawer's `Show` in `SelectedEventDetails`. Each remounted on the landing, disposing the confirmation's owner. #13722's redraw keeps the id, so its tests passed; no test changed the id under open details.

## Fix

The selection keeps a key that only choosing another event (`select` of a different occurrence) changes. `land`, `reanchor`, `refresh` and choosing the open occurrence again keep it, and `close` clears it. The context exposes it as `selectedEventKey`. The wrapper and both overlays key on it, so details that follow a move made elsewhere, a same-tab move or a created event's server copy stay mounted, while a click on another event still opens fresh ones. Since the delete confirmation can now outlive a follow, it reads the event live instead of the copy it was opened with, so it deletes a created event's server copy rather than its local id.

## How it was found

A dev walk of #13754 tagged the card and drawer elements and watched them through another tab's move. Both came back as new elements, and the confirmation closed as the move landed.

## Prevention

`moved-elsewhere.browser.e2e.ts`, in `just test-calendar-details-browser` on desktop and phone, opens the delete confirmation, moves the event elsewhere (`?follow`), and checks the details are the same element, show the new date, still have the confirmation open with the keyboard in it, and still delete. It fails on main on both. The browser test lands the details before the moved chip is drawn, then moves them onto it, as the app can. `CalendarViewContext.test.tsx` checks the key survives `land`, `reanchor`, `refresh`, a repeated choice and a followed move from a page, changes for another event and clears on close. `moved-elsewhere.browser.e2e.ts`'s `?follow=created` case opens the confirmation on a created event, lands the server's copy and checks Delete deletes that copy; it fails with the confirmation reading the event it was opened with. The calendar `AGENTS.md` now says to key anything mounted for the open details on the selection, never the occurrence id.

## Prior art

- [#13754](https://github.com/macro-inc/macro/pull/13754) (`2026-12-04-pr13754-keep-an-events-details-open-when-another-tab-moves-it.md`): made the details follow a move made elsewhere. Its claim that the card stays mounted is corrected there.
- [#13722](https://github.com/macro-inc/macro/pull/13722) (`2026-12-04-pr13722-keep-a-delete-confirmation-open-while-the-calendar-redraws-the-event.md`): keyed the card on the occurrence id rather than the anchor, which fixed redraws that keep the id but not landings that change it.
- [#12120](https://github.com/macro-inc/macro/pull/12120) (`2026-11-25-pr12120-keep-details-open-on-an-event-you-just-moved.md`): the same-tab move that `land` follows; it remounted the details the same way.
- [#12098](https://github.com/macro-inc/macro/pull/12098) (`2026-11-25-pr12098-close-new-events-sooner-and-show-their-server-copy.md`): a created event's details landing on the server copy, which changes the id too.
- [#13613](https://github.com/macro-inc/macro/pull/13613) (`2026-12-04-pr13613-keep-event-chips-mounted-when-one-event-changes.md`): the same lesson on chips: key on a stable identity and pass what changes as live props.
