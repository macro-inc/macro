---
pr: 843
title: "fix(calendar): keep Shift+Tab from the event composer near its event"
date: 2026-12-11
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar/utils/composer-focus.test.ts"
  - "apps/web/src/features/calendar/utils/composer-focus.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-11-pr843-keep-shift-tab-from-the-event-composer-near-its-event.md"
severity: user-facing
source: written
---

# fix(calendar): keep Shift+Tab from the event composer near its event

[#843](https://github.com/macro-inc/macro-internal/pull/843).

## Symptom

On desktop, Shift+Tab from the floating event composer's first control left
the editor for the sidebar's resize handle, and Tab past its last control left
the calendar, so a keyboard user lost their place.

## Root cause

The composer is a non-modal popover portaled after the rest of the page, so the
browser's Tab order around it follows the DOM, not the screen: before the portal
sits the sidebar, after it nothing of the calendar. The details card had the
same problem and kept its own fix in `leaveCardByTab`; the composer never got
one. A composer opened while nothing had focus also recorded the page body as
its opener, which can't take focus.

## Fix

The card's Tab handling moved into `leaveSurfaceByTab` in `composer-focus.ts`,
and the composer uses it around the element its Escape returns focus to:
Shift+Tab from its start goes back there, Tab past its end goes on to what
follows it, and menus, pickers and popups inside keep their own order. The page
body no longer counts as an opener, so focus falls back to the calendar.

## How it was found

Keyboard walk of a guest's copy of an event on dev while verifying #756.

## Prevention

`composer-focus.test.ts` covers Shift+Tab from the start, Tab past the end with
a nested dialog and popup portaled after the last control, Tab inside those
popups, and the page body as an opener. Each failed without its part of the
fix.

## Prior art

- [#756](https://github.com/macro-inc/macro-internal/pull/756): the details card's Shift+Tab went to the sidebar resize handle for the same reason; `leaveCardByTab` fixed the card only, and this shares it.
- [#605](https://github.com/macro-inc/macro-internal/pull/605): the composer's return target was an unmounted menu item; a return target has to be connected and focusable, which now also rules out the page body.
- [macro#13785](https://github.com/macro-inc/macro/pull/13785): hover cards portaled to the end of the page skipped the page's Tab order; `focusAfterTrigger` routes Tab at the edges relative to the trigger, which both surfaces reuse.
