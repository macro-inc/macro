---
pr: 11984
title: "fix(tasks): keep a due time when a card moves to another due column"
date: 2026-11-24
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/queries/task-board-queries.test.ts"
  - "apps/web/src/features/tasks-view/queries/task-board-queries.ts"
  - "apps/web/src/features/tasks-view/queries/task-board.test.ts"
  - "apps/web/src/features/tasks-view/queries/task-board.ts"
  - "apps/web/src/features/tasks-view/queries/task-gantt-queries.ts"
severity: user-facing
source: backfilled
---

# fix(tasks): keep a due time when a card moves to another due column

[#11984](https://github.com/macro-inc/macro/pull/11984), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Dropping a board card on a due date column saved the column's day with no time, so a due date at 5:00 PM became that day as a whole day, and a start with a time later that day was then pulled back by the server to that midnight, losing its time too. `taskDeadlineMoveWrites` now builds what a deadline drop saves: the due date on the column's day at its own time of day in the calendar's time zone (or still a whole day when it had no time), and, when the start would be left after it, the start moved to the same moment, as a start time picked past the due date already does. The start is written first, since it is earlier than the saved due date, so neither write is clamped by the server or logs a second start change. `taskBoardMoveValue` no longer takes the due date grouping, and the timeline's group moves skip it explicitly, which they already did through their property check. A due date without a time still moves a timed start on that day to the whole day, which is the server's start-and-due rule and is left as it is.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/tasks-view/queries/task-board-queries.test.ts`
- `apps/web/src/features/tasks-view/queries/task-board.test.ts`

## Prior art

_not recorded_
