---
pr: 13743
title: "fix(time-tracking): refused typed times, arrow keys on the kinds, the panel's place"
date: 2026-12-04
area: "time-tracking"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/calendar/browser-test/composer.browser.e2e.ts"
  - "apps/web/src/features/calendar/components/composer/parts/ComposerKind.tsx"
  - "apps/web/src/features/calendar/context/composer-task-tab-context.ts"
  - "apps/web/src/features/calendar/views/composer/CalendarDesktopPlacement.tsx"
  - "apps/web/src/features/calendar/views/composer/ComposerTaskTab.tsx"
  - "apps/web/src/features/time-tracking/browser-test/fixture.tsx"
  - "apps/web/src/features/time-tracking/browser-test/planning.browser.e2e.ts"
  - "apps/web/src/features/time-tracking/views/mobile/plan-time-page.tsx"
  - "apps/web/src/features/time-tracking/views/task-time-desktop.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(time-tracking): refused typed times, arrow keys on the kinds, the panel's place

[#13743](https://github.com/macro-inc/macro/pull/13743), merged 2026-12-04.

## Symptom

- On the phone Plan time page, typing a time that had passed (`today 2-3am`) said why it couldn't be planned, yet Plan stayed on and planned today 2 PM, which nobody typed.
- In a calendar slot's new-event popover, the arrow keys on Event, Task and Out of office stopped at Task: the next key went to the task search.
- On a task, an open Time panel jumped to another line when planning or logging changed the pill's width.

## Root cause

- The page's Day, Start and Length fields follow the typed line, and a line that reads as nothing left them at the reading of the keystroke before (`today 2`). Plan only checked the fields, not whether the line they followed could be planned.
- Choosing a kind swaps the popover's body, and the new body took focus for its first field on mount whatever made the choice, so a keyboard choice lost focus from the radio group it was made in.
- The panel was anchored to the pill itself. The pill sits in a wrapping property row, so a narrower or wider pill moved to another line and the panel was placed again under it.

## Fix

- Plan is off while the fields follow a line that can't be planned, until the line reads again or a field is changed by hand.
- A choice made from the keyboard keeps focus on the chosen kind across the swap; a click still focuses the search or the title. The kind is set before the Task body unmounts, so the remounted group has it checked.
- The panel keeps the pill's place from when it opened, measured against the row so it scrolls with the page, until it closes. A row that changes width (a resized window, a toggled sidebar) rewraps every property, so the panel then takes the pill's new place; the row is watched while the panel is open, so a resize that moves nothing is not read later as one.

## How it was found

A dev walk of planning on a task, its slot popover and its phone sheet, after the work that added planning from the keyboard.

## Prevention

Browser tests in `planning.browser.e2e.ts` (a refused typed time leaves Plan off until a field changes; the open panel stays where it opened while the pill rewraps its row, which fails by 120 px without the fix, moves with the pill when the row itself changes width, and holds through a later rewrap after a row resize that moved nothing; each fails by 120 px without its part of the fix) and `composer.browser.e2e.ts` (the arrow keys move through Event, Task and Out of office with focus on the choices, and a click still focuses the search or the title).

## Prior art

- [#8236](https://github.com/macro-inc/macro/pull/8236): the email list lost keyboard focus when the thread view in its place unmounted; a mount-time focus handoff gives it back.
- [#13119](https://github.com/macro-inc/macro/pull/13119): a click on a Cmd+K category focused its radio; a pointer marker on the group, cleared by a key, sends clicks back to the search and keeps the arrow keys on the radios. The kind choices here use the same marker.
- [#13539](https://github.com/macro-inc/macro/pull/13539): swapping a booking page's times for the details step unmounted the focused control and nothing took focus; what holds focus has to outlive the swap.
