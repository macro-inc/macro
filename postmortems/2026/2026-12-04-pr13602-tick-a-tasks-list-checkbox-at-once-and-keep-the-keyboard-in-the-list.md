---
pr: 13602
title: "fix(calendar): tick a Tasks list checkbox at once and keep the keyboard in the list"
date: 2026-12-04
area: "calendar"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/calendar-view/views/mobile/calendar-sidebar.tsx"
  - "apps/web/src/features/calendar-view/views/shared/calendar-tasks-list.tsx"
  - "apps/web/src/features/calendar-view/views/tasks-section.tsx"
  - "apps/web/src/features/calendar/AGENTS.md"
  - "apps/web/src/features/calendar/browser-test/tasks-list.browser.e2e.ts"
  - "apps/web/src/features/calendar/browser-test/tasks-list.html"
  - "apps/web/src/features/calendar/browser-test/tasks-list.tsx"
  - "apps/web/src/features/calendar/browser-test/vite.config.ts"
  - "apps/web/src/features/calendar/components/tasks/TaskSidebarList.tsx"
  - "apps/web/src/features/calendar/components/tasks/TaskSidebarRow.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-task-actions.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-04-pr13602-tick-a-tasks-list-checkbox-at-once-and-keep-the-keyboard-in-the-list.md"
severity: user-facing
source: written
---

# fix(calendar): tick a Tasks list checkbox at once and keep the keyboard in the list

[#13602](https://github.com/macro-inc/macro/pull/13602), merged 2026-12-04.

## Symptom

Pressing a task's checkbox in the calendar's Tasks list (desktop section and phone drawer) showed nothing for about 1.2s, then the row vanished, by mouse or keyboard. After Space completed a row, keyboard focus fell to the page body.

## Root cause

The row's checkbox read only the task's cached status. The status save is optimistic, but the open-task list learns of it only when the GraphQL cache re-evaluates the list, about a second later, and at that point it drops the row rather than showing it completed. Nothing handled the row's removal, so the browser moved focus from the removed checkbox to the body.

## Fix

A pressed row keeps its own `completing` flag, so its checkbox reads completed at once and stays ticked until the list drops the row. If the save is refused, `complete`'s new `onRefused` clears the flag. The list moved from the view into `components/tasks/TaskSidebarList.tsx`, which takes its source, actions and heading as props. When a row that holds keyboard focus (`:focus-visible`) leaves, its cleanup records the rows before it while it is still in place. After the list redraws, it focuses the checkbox of the row now in that place, else the previous row's, else the heading each side panel passes in: the desktop collapse trigger, or the phone drawer's `Tasks` heading.

## How it was found

A dev walk of the calendar Tasks list, by mouse and keyboard.

## Prevention

`features/calendar/browser-test/tasks-list.browser.e2e.ts` runs the real list over a list the test controls. It checks that a press ticks at once and the row leaves only when the list drops it, that a refused save takes the tick back, that the keyboard moves to the next row, the previous row, or the heading, and that a mouse completion leaves no hidden focus on the next row. The tick tests fail without the `completing` flag, and the three keyboard tests fail without the handoff, with focus left on the body.

## Prior art

- [#13283](https://github.com/macro-inc/macro/pull/13283) fix(tutorials): keeps the keyboard after dismissing a tutorial by picking a neighbour before the entry goes. The same rule is used here, applied when the row actually leaves.
- [#13391](https://github.com/macro-inc/macro/pull/13391) returns focus to the list when clearing the selection unmounts the toolbar that held it: the same class of focus loss on unmount.
- [#8236](https://github.com/macro-inc/macro/pull/8236) gives the Mail list keyboard focus when it remounts.
- [#13435](https://github.com/macro-inc/macro/pull/13435) introduced the calendar Tasks list.
