---
pr: 604
title: "fix(calendar): show due flags for added and planned tasks"
date: 2026-12-10
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/views/agenda/AgendaWindow.tsx"
  - "apps/web/src/features/calendar-view/views/shared/calendar-tasks-list.tsx"
  - "apps/web/src/features/calendar-view/views/shared/sidebar-tasks-context.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-task-flags.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-tasks.ts"
  - "apps/web/src/features/calendar/primitives/create-tasks-due-in-range.test.ts"
  - "apps/web/src/features/calendar/primitives/create-tasks-due-in-range.ts"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-10-pr604-show-due-flags-for-added-and-planned-tasks.md"
severity: user-facing
source: written
---

# fix(calendar): show due flags for added and planned tasks

[#604](https://github.com/macro-inc/macro-internal/pull/604).

## Symptom

When a task assigned to someone else was added to the calendar sidebar's Tasks list (via `+`, stored in `calendar-added-tasks:v1`) or listed via a planned block, and given a due date (whole day or timed), the sidebar row showed the due date, but Week, Day, 3 days, Month, and Agenda rendered no due flag or timed due pin for it.

## Root cause

`useDueWindowQuery` in `apps/web/src/features/calendar/hooks/use-calendar-tasks.ts` built its query context through `viewContext`, which hardcoded `tab: 'my-tasks'` (filtering to assignee equals viewer). Meanwhile, the sidebar Tasks list (`createSidebarTasks`) already widened its membership to include hand-added ids (`createSidebarTaskPreferences`) and next-28-days planned task ids read under `tab: 'team-tasks'`. Additionally, `CalendarSidebarTasksProvider` lived inside the desktop and phone sidebars rather than at the workspace level, so `Page.tsx` and `AgendaWindow.tsx` had no reactive access to added or planned task membership (especially on phones while the navigation drawer was closed).

## Fix

Hoisted added-task preferences and next-28-days `PlannedTasks` into a single workspace-level `CalendarTaskMembershipProvider` mounted in `Workspace.tsx` and shared by the desktop sidebar, phone sidebar, `Page.tsx`, and `AgendaWindow.tsx`. Extended `createTasksDueInRange` and added `createCalendarTaskDues` to merge chunked by-id due-window queries (20 ids per batch, under `tab: 'team-tasks'` with the padded due window and canceled-task exclusion) into the page's due flags without duplicates, and without delaying or blanking primary flags while extra reads load or if they fail.

## How it was found

A user report verified in the DOM and code: a hand-added task assigned to another person with a saved due date appeared in the sidebar list with its due date, while no `.calendar-task-due` element rendered on the calendar grid.

## Prevention

Added reactive unit tests in `apps/web/src/features/calendar/primitives/create-tasks-due-in-range.test.ts` covering extra-source merging, deduplication against primary tasks, loading/failure isolation, 20-id chunking across covering 91-day windows, live updates on add/remove/due-date change, and N/2N read bounds (1,000 and 2,000 account tasks). Updated `apps/docs/product/calendar.mdx` and `docs/agent-guide/calendar.md`.

## Prior art

- [#14520](https://github.com/macro-inc/macro/pull/14520): introduced hand-added sidebar tasks (`calendar-added-tasks:v1`) and chunked `tab: 'team-tasks'` by-id reads in `createSidebarTasks`, but left `useDueWindowQuery` scoped to `tab: 'my-tasks'`.
- [#13546](https://github.com/macro-inc/macro/pull/13546): ensured `+N more` carries the due flag when a day's all-day tasks fold into overflow.
