---
pr: 756
title: "fix(calendar): move keyboard focus into event details from every entry point"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-call-sidebar.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.test.tsx"
  - "apps/web/src/features/calendar-view/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/calendar-view/components/month/MonthDaySheet.tsx"
  - "apps/web/src/features/calendar-view/views/composer/CalendarComposerSurface.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-bars.tsx"
  - "apps/web/src/features/meetings/components/call-sidebar.tsx"
  - "apps/web/src/features/meetings/context/call-sidebar.ts"
  - "apps/web/src/lib/core/component/hover-card-keyboard.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr756-move-keyboard-focus-into-event-details-from-every-entry-point.md"
severity: user-facing
source: written
---

# fix(calendar): move keyboard focus into event details from every entry point

[#756](https://github.com/macro-inc/macro-internal/pull/756).

## Symptom

With the keyboard, event details opened from a phone Month day's event list
or from Upcoming events left focus on the day button or the row, up to 30 Tab
presses from the card. Tab past the card's last control left the page, and
Shift+Tab from its start went to the sidebar resize handle. Edit event on a
guest's copy left focus on the event behind the editor.

## Root cause

Four separate gaps around #605's keyboard focus request:

- The day sheet keeps Corvu's `restoreFocus`, which refocuses the element
  focused before it opened one paint after it closes. Choosing an event
  closes the sheet and opens the details drawer in the same batch, so the
  restore ran after the drawer had taken focus and moved it back to the day
  button.
- The Upcoming events row called `selectEvent` without the keyboard flag the
  grid, agenda and phone rows pass.
- The details card is portaled into the calendar's boundary, so the browser's
  tab order runs from its last control to whatever follows the boundary, not
  to what follows the event.
- The composer focused `querySelector('textarea')` on open. A guest's copy
  disables the title, `focus()` on a disabled field does nothing, and the
  fallback to the composer itself never ran.

## Fix

The day sheet prevents its final focus when it handed over to an event, the
composer or a task. Upcoming events rows pass keyboard activation. The card
sends Tab at its edges to the event or past it, with the helper hover cards
use, which now skips inert elements (the calendar's inactive pages). The composer focuses its first enabled title, or itself.

## How it was found

A keyboard-only dev check of #605.

## Prevention

`SelectedEventDetails.test.tsx` covers leaving the card by Tab and Shift+Tab.
The day sheet handoff, the Upcoming events row and the guest copy's editor
were checked in a browser: the sheet's restore runs one paint after its
close animation, and the views it involves are not mounted in unit tests.

## Prior art

- #605 added the keyboard focus request and covered the grid, agenda, docked
  card and phone week; these are the entry points it missed.
- #13785 gave event mention cards the same Tab order out of a portaled card
  (`hover-card-keyboard.ts`), which this reuses.
