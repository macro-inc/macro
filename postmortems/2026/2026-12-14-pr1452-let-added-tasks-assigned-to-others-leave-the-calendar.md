---
pr: 1452
title: "fix(calendar): let added tasks assigned to others leave the calendar"
date: 2026-12-14
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-view/views/shared/calendar-tasks-list.tsx"
  - "apps/web/src/features/calendar-view/views/shared/task-due-card.tsx"
  - "apps/web/src/features/calendar-view/views/shared/task-due-details-body.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-task-flags.ts"
  - "apps/web/src/features/calendar/primitives/create-sidebar-task-preferences.ts"
  - "apps/web/src/features/calendar/primitives/create-sidebar-tasks.test.ts"
  - "apps/web/src/features/calendar/primitives/create-sidebar-tasks.ts"
  - "apps/web/src/features/calendar/utils/calendar-task-entity.test.ts"
  - "apps/web/src/features/calendar/utils/calendar-task-entity.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar.ts"
  - "apps/web/tests/functional/calendar-composer-times.spec.ts"
  - "apps/web/tests/functional/calendar-composer-times/task-cards.tsx"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-14-pr1452-let-added-tasks-assigned-to-others-leave-the-calendar.md"
severity: user-facing
source: written
---

# fix(calendar): let added tasks assigned to others leave the calendar

[#1452](https://github.com/macro-inc/macro-internal/pull/1452).

## Symptom

A task assigned only to someone else, added by hand to the calendar's Tasks list, could not be removed once it had a due date. Its due flag stayed on the grid, its Due date card was view-only with no removal, and the list row had no remove button. Only clearing browser storage took it off.

## Root cause

The `removable` rule in `calendar-tasks-list.tsx` offered removal only for an added task with no due date and no planned time. That fits the viewer's own tasks, which the list keeps through their date whether added or not, but for a task not assigned to the viewer the hand-add is the only reason it is listed. The rule never looked at the assignee. The Due date card had no removal at all, so the grid gave no way out either.

Making removal reachable from the card exposed a second gap. `createSidebarTasks` kept the picked task and the session's selected ids in its own signals, cleared only by the list's own remove, and placed any loaded task with a due date that was not added into the dated group. A removal made outside the list, or a by-id read that kept its last answer while it refetched, would put the removed task back as a dated row.

## Fix

`calendarTaskRemovable` decides removal for both surfaces from the task data they already hold: added, no planned time of the viewer's, and undated or not assigned to the viewer. The list uses it, and the Due date card shows **Remove from calendar** under the same rule, removing the id through `CalendarTaskMembershipProvider`'s preferences, the one owner the list and the due flags read. `createSidebarTasks` now derives its picked and selected reads from the stored ids and places only the viewer's own dated tasks and planned tasks in the dated group, so a removal from anywhere takes the row and the flag off at once. Agenda had no focus target once the removed row left, so a card opened there now returns focus to the row's day section, as the grid returns it to the day cell.

## How it was found

A user report: a teammate's task added to the calendar stayed in Week view with a view-only Due date card and no way to remove it.

## Prevention

Unit tests for the removal rule (`calendar-task-entity.test.ts`) and for a removal made outside the list while a by-id read still answers (`create-sidebar-tasks.test.ts`), plus functional specs for the card action by keyboard (Enter and Space) and touch, including where focus lands (`calendar-composer-times.spec.ts`). Each fails without the change.

## Prior art

- [#14520](https://github.com/macro-inc/macro/pull/14520) added hand-added tasks and the `removable` rule; the gap starts there.
- [#604](https://github.com/macro-inc/macro-internal/pull/604) (`2026-12-10-pr604-show-due-flags-for-added-and-planned-tasks.md`) carried added tasks into the due flags through `CalendarTaskMembershipProvider`; removal is the next consumer of that membership, and this fix uses the same owner.
- [#13602](https://github.com/macro-inc/macro/pull/13602) (`2026-12-04-pr13602-tick-a-tasks-list-checkbox-at-once-and-keep-the-keyboard-in-the-list.md`) moves keyboard focus when a row leaves the list; the list's removal reuses it.
