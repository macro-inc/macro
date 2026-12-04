---
pr: 13754
title: "fix(calendar): keep an event's details open when another tab moves it"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/CalendarViewContext.tsx"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
severity: user-facing
source: written
---

# fix(calendar): keep an event's details open when another tab moves it

[#13754](https://github.com/macro-inc/macro/pull/13754).

## Symptom

With an event's details open (the desktop card or the phone drawer), a move of that event to another time from another tab or device closed the details about a second after the move landed. An open delete confirmation closed with them, and nothing said why.

## Root cause

A standalone event's occurrence key is its start, so a move gives the open occurrence a new key and a new chip id. `refreshSelectedEventFromPage` follows a move only when this tab made it: `onCalendarOccurrenceMoved` names the replacing occurrence, and `isCalendarOccurrenceMoving` keeps the details open until then. Both are per page. For a move made elsewhere, nothing names the replacement, so the first current page without the old key took the last branch and called `closeEventDetails`.

## Fix

When the open occurrence is gone from a current page, it is neither a create nor a move this tab is waiting on, and the page shows the same standalone event exactly once, the details land on that occurrence (`movedElsewhere`). This is the same `land` a same-tab move uses, so the chip, the URL's occurrence and the card follow it. The card is keyed on the event id (#13722), which was taken to keep it mounted and an open confirmation open. It did not: that id is the occurrence's, which the move changes, so the card and drawer remounted and closed the confirmation; [#13769](https://github.com/macro-inc/macro/pull/13769) keys them on the selection instead. A series occurrence still closes, because another occurrence of a series never stands for it. An event moved onto a hidden calendar closes as before. A page that is still loading or syncing decides nothing, as it already did for closing. Only grid selections follow: a list reads its own copy of the event, which can be newer than the grid's. The landing leaves the event's notifications as they were, because nobody may be looking at the tab. `calendar.event.details.page_outcome` records each follow, and each close of details whose event should be on the page but isn't, with the event id, because neither was visible before.

## How it was found

A dev verification walk of the delete confirmation fix (#13722) moved the open event from a second tab. The card closed in every round on desktop and on the phone.

## Prevention

`CalendarViewContext.test.tsx` opens details on an event and serves a page with the event under its new key, as another tab's move leaves it. The details follow it to its new chip and name the new occurrence, and they wait for a current page first. Both tests fail without the fix. One test per guard checks the cases that still close or stay: a series occurrence, a changed occurrence of a series, an event that became a series, an event the page draws twice, a teammate's card, and a list selection. `calendar-view.test.tsx` checks that a move made elsewhere leaves the event's notifications alone, while the person's own move still marks them read. The same-tab test that expected a close when a move's answer did not name the new occurrence now expects the follow, which is the same situation.

## Prior art

- [#12120](https://github.com/macro-inc/macro/pull/12120) (`2026-11-25-pr12120-keep-details-open-on-an-event-you-just-moved.md`): the same close for a move made in this tab, fixed by following the occurrence the move's answer names. This fix covers the moves that answer never reaches.
- [#12098](https://github.com/macro-inc/macro/pull/12098) (`2026-11-25-pr12098-close-new-events-sooner-and-show-their-server-copy.md`): details on a created event move to the server's copy when the create lands. The same pattern: re-key the selection to what replaced it instead of treating the old key's absence as removal.
- [#13722](https://github.com/macro-inc/macro/pull/13722) (`2026-12-04-pr13722-keep-a-delete-confirmation-open-while-the-calendar-redraws-the-event.md`): the card is keyed on the event id, so landing on the same event's new occurrence updates it in place and keeps an open confirmation.
- [#13601](https://github.com/macro-inc/macro/pull/13601) (`2026-12-04-pr13601-reopen-a-teammates-time-off-card-after-the-tab-was-hidden.md`): team cards closed by a refresh reopen in place. Team projections are left to that path here.
