---
pr: 829
title: "fix(calendar): move focus into time off details opened from the keyboard"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/calendar-focus-target.ts"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.tsx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/primitives/create-agenda-occurrence-focus.ts"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaOccurrence.tsx"
  - "apps/web/src/features/calendar-view/views/mobile/month-bars.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr829-move-focus-into-time-off-details-opened-from-the-keyboard.md"
severity: user-facing
source: written
---

# fix(calendar): move focus into time off details opened from the keyboard

[#829](https://github.com/macro-inc/macro-internal/pull/829).

## Symptom

In the calendar sidebar's Upcoming time off list, Enter on a row opened the
absence's details, but keyboard focus stayed on the row, so the next Tab moved
through the sidebar instead of the details.

## Root cause

Details take focus only when the caller of `selectEvent` passes `{ focus: true }`,
which each entry point sets from `isKeyboardActivation`. The time off row never
read how it was activated. When the team overlay draws the absence, the row hands
the opening to the grid through `calendarFocus.focusOccurrence`, and that request
carried no keyboard flag, so the grid, agenda and phone month consumers selected
the chip without it.

## Fix

The row passes keyboard activation to `selectEvent` when it opens on itself, and
adds `focus` to the occurrence request when it opens on the grid. Every consumer
of a focus request (the grid page, agenda rows, phone month bars and the list's
own in-place reopen) passes `{ focus: true }` when the request asks for it.
Requests that don't, such as a reopened team card, leave focus where it is.

## How it was found

Keyboard walk on dev while verifying #756, which fixed the same gap for
Upcoming events rows.

## Prevention

`CalendarSidebar.test.tsx` checks that a keyboard press opens the row's details
with focus and a click does not, and that the grid request carries the flag and
its fallback keeps it. Both failed before the fix.

## Prior art

- [#756](https://github.com/macro-inc/macro-internal/pull/756): the Upcoming events row dropped the keyboard flag; each entry point that opens details has to pass it.
- [#605](https://github.com/macro-inc/macro-internal/pull/605): added `isKeyboardActivation` and the opt-in focus request; a caller that omits it leaves focus behind.
- [macro#9199](https://github.com/macro-inc/macro/pull/9199): introduced opening a time off row on its grid chip through `focusOccurrence`, whose request carried only the occurrence.
- [macro#13601](https://github.com/macro-inc/macro/pull/13601): reopens a teammate's card through the same focus path; a reopen is not a keyboard press and must not take focus.
- [macro#8152](https://github.com/macro-inc/macro/pull/8152): time off rows keep keyed identity so the card keeps its anchor across refetches; unchanged here.
