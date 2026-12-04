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
source: enriched
---

# fix(tasks): keep a due time when a card moves to another due column

[#11984](https://github.com/macro-inc/macro/pull/11984), merged 2026-11-24.

## Symptom

Moving a task card to another due-date column could drop the due time and pull its start back to midnight.

## Root cause

The board saved the column's date as a whole day, and the server adjusted a start that fell after the resulting due date.

## Fix

`taskDeadlineMoveWrites` preserves the task's due time on the target day in the calendar time zone. If its start would fall after the deadline, the board writes the adjusted start before the new due date.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/tasks-view/queries/task-board-queries.test.ts` and `task-board.test.ts` cover due-time retention and write order.

## Prior art

None found.
