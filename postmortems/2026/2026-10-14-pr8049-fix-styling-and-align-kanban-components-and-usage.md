---
pr: 8049
title: "fix(databases): fix styling and align kanban components and usage"
date: 2026-10-14
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/components/kanban/kanban-board-content.tsx"
  - "apps/web/src/components/kanban/kanban-board-types.ts"
  - "apps/web/src/components/kanban/kanban-board.tsx"
  - "apps/web/src/components/kanban/kanban-virtualizer.test.ts"
  - "apps/web/src/components/kanban/kanban-virtualizer.ts"
  - "apps/web/src/components/kanban/kanban.tsx"
  - "apps/web/src/components/ui/components/DeleteDialog.tsx"
  - "apps/web/src/features/database/components/board-lane-header.tsx"
  - "apps/web/src/features/database/components/board-menu.tsx"
  - "apps/web/src/features/database/components/database-board.drag.test.tsx"
  - "apps/web/src/features/database/components/database-board.test.tsx"
  - "apps/web/src/features/database/components/database-board.tsx"
  - "apps/web/src/features/database/components/database-editor-toolbar.tsx"
  - "apps/web/src/features/database/components/database-search.tsx"
  - "apps/web/src/features/database/components/database-table.test.tsx"
  - "apps/web/src/features/database/components/database-toolbar.tsx"
  - "apps/web/src/features/database/components/grid-cell.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/components/new-board-group.tsx"
  - "apps/web/src/features/database/components/option-picker.test.tsx"
  - "apps/web/src/features/database/components/option-picker.tsx"
  - "apps/web/src/features/database/components/view-control-popover.tsx"
  - "apps/web/src/features/database/core/grid-cell-editor.ts"
  - "apps/web/src/features/database/tests/board-layout.ts"
  - "apps/web/src/features/database/views/database-board-view.test.tsx"
  - "apps/web/src/features/database/views/database-board-view.tsx"
  - "apps/web/src/features/database/views/database-records-view.test.tsx"
  - "apps/web/src/features/tasks-view/components/task-board-composition.test.ts"
  - "apps/web/src/features/tasks-view/components/task-board.tsx"
  - "apps/web/src/features/tasks-view/views/task-board-view.tsx"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): fix styling and align kanban components and usage

[#8049](https://github.com/macro-inc/macro/pull/8049), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/kanban/kanban-virtualizer.test.ts`
- `apps/web/src/features/database/components/database-board.drag.test.tsx`
- `apps/web/src/features/database/components/database-board.test.tsx`
- `apps/web/src/features/database/components/database-table.test.tsx`
- `apps/web/src/features/database/components/grid-cell.test.tsx`
- `apps/web/src/features/database/components/option-picker.test.tsx`
- `apps/web/src/features/database/tests/board-layout.ts`
- `apps/web/src/features/database/views/database-board-view.test.tsx`
- `apps/web/src/features/database/views/database-records-view.test.tsx`
- `apps/web/src/features/tasks-view/components/task-board-composition.test.ts`

## Prior art

_not recorded_
