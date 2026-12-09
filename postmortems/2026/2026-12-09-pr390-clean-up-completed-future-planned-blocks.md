---
pr: 390
title: "fix(calendar): clean up completed future planned blocks and polish narrow, light, pin, and timer states"
date: 2026-12-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/docs/product/calendar.mdx"
  - "apps/web/src/features/calendar-view/components/Page.tsx"
  - "apps/web/src/features/calendar-view/views/calendar-sessions.tsx"
  - "apps/web/src/features/calendar-view/views/shared/planned-tasks.tsx"
  - "apps/web/src/features/calendar/calendar-phone-grid.css"
  - "apps/web/src/features/calendar/calendar.css"
  - "apps/web/src/features/calendar/components/CalendarGrid.test.tsx"
  - "apps/web/src/features/calendar/components/CalendarGrid.tsx"
  - "apps/web/src/features/calendar/components/agenda/AgendaSessionRow.tsx"
  - "apps/web/src/features/calendar/components/sessions/SessionBlockContent.tsx"
  - "apps/web/src/features/calendar/components/tasks/TaskDueChip.tsx"
  - "apps/web/src/features/calendar/core/calendar-session.test.ts"
  - "apps/web/src/features/calendar/core/calendar-session.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer-cache.test.ts"
  - "apps/web/src/features/time-tracking/primitives/running-timer.test.ts"
  - "apps/web/src/features/time-tracking/views/shared/timer-actions.test.ts"
  - "apps/web/src/features/time-tracking/views/task-timer-button.test.tsx"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/time-tracking.graphql"
  - "docs/agent-guide/calendar.md"
  - "postmortems/2026/2026-12-09-pr390-clean-up-completed-future-planned-blocks.md"
severity: user-facing
source: written
---

# fix(calendar): clean up completed future planned blocks and polish narrow, light, pin, and timer states

[#390](https://github.com/macro-inc/macro-internal/pull/390).

## Symptom

1. Completing a task from a future planned block's editor (popover on desktop, bottom sheet on phone) left a stale, unclickable block on the calendar grid and a stale planned mark in the sidebar until reload, while completing from the block checkbox or completing a block covering now worked.
2. On light theme, planned task blocks rendered white on a white grid.
3. On phone and narrow viewports, Day and 3-day planned blocks hid their time ranges, narrow phone Week planned blocks showed only a checkbox, timed due pins overflowed their time label into the next day column, and tapping a timed due pin hit the 38px touch checkbox and completed the task instead of opening it.
4. Starting a timer from a planned block that did not cover the current time showed no running count on that block.

## Root cause

1. `CalendarSessions` and `PlannedTasks` did not close the editor before completing a future task (unlike remove and log), and non-keyed `<Show>`/`<Match>` accessors in `CalendarSessions`, `PlannedTasks`, and `CalendarChipContent` could throw a SolidJS stale read when a future session disappeared mid-update, aborting FullCalendar's reactive update pass; `PlannedTasks` also kept closed tasks' future sessions and unconditionally fell back to a stale `current.session`.
2. `.calendar-task-session` used `--color-surface-3`, which is `#ffffff` in `macro-light.ts` — identical to the `--color-surface-2` grid background.
3. `SessionBlockContent` hid time whenever `isNarrow` was true (derived from viewport width alone, even in wide single-day phone Day view), lacked container-query narrowing for 35px phone Week columns, and `TaskDueTimedMarker` rendered an interactive `TaskCheck` with `touch:before:-inset-3` inside an `overflow: visible` container.
4. `TimeTrackingFields` did not select `runningTimer.plannedSessionId` (already exposed by the server), so `CalendarSessions` only matched a running timer to blocks spanning `timer.now()`, and `AgendaSessionRow` used truthy `<Show when={props.timerSeconds}>` which hid `0:00`.

## Fix

- Close session details before completing when `blockDropsOnTaskClose(block, now)` is true, retain the last valid value via `createMemo` inside non-keyed `<Show>`/`<Match>` branches in `CalendarSessions`, `PlannedTasks`, and `CalendarChipContent`, and filter closed tasks' future sessions out of `PlannedTasks` while keeping the out-of-window fallback only for sessions moved beyond the 28-day window.
- Switch planned block fill and border to opaque `color-mix(in oklab, var(--color-content-0) ..., var(--color-surface-2))` tokens so task cards read clearly against the grid in both light and dark themes.
- Add `shouldShowSessionTime` so Day, 3-day, and Month keep time on narrow viewports, add container-query rules on `.calendar-session-content` (`< 4.5rem`) and `.calendar-task-due-pin` (`< 5rem`) plus `overflow-x: clip` / `overflow-hidden` so narrow phone Week blocks show titles and due pins never spill across columns, and omit the inline `TaskCheck` from `TaskDueTimedMarker` on touch devices (`showTimedDueCheck: !isTouchDevice()` in `Page.tsx`) so desktop keeps completing timed due pins from the grid while touch taps always open the task.
- Select `plannedSessionId` in `TimeTrackingFields`, match the running timer to its started block via `blockShowsRunningTimer` (falling back to `blockSpans` when started without a session), and check `props.timerSeconds !== undefined` in `AgendaSessionRow`.

## How it was found

Desktop and phone (390×844 touch, light theme) preview walkthrough of planned task blocks and timed due pins.

## Prevention

Added unit tests in `calendar-session.test.ts` for `blockDropsOnTaskClose`, `shouldShowSessionTime`, and `blockShowsRunningTimer`, and unmocked DOM tests in `CalendarGrid.test.tsx` for future vs. active block completion and teardown, narrow Day/3-day/Week time visibility, timed due pin behavior on non-touch (checkbox completes, pin opens) vs. touch (no checkbox, tap opens), and zero-second timer rendering.

## Prior art

- [#13063](https://github.com/macro-inc/macro/pull/13063) postmortems/2026/2026-12-02-pr13063-keep-phone-search-from-crashing-while-a-filter-is.md: SolidJS non-keyed `<Match>` threw a stale read during reactive teardown; fixed by retaining the last valid value in `createMemo((last) => source() ?? last, untrack(initial))`.
- [#13759](https://github.com/macro-inc/macro/pull/13759) postmortems/2026/2026-12-04-pr13759-leave-a-project-s-page-after-deleting-it.md: Deleting an entity while its view remained mounted triggered `Stale read from <Show>.`.
