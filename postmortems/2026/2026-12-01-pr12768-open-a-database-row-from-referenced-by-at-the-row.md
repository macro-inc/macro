---
pr: 12768
title: "fix(projects): open a database row from Referenced by at the row"
date: 2026-12-01
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/block-database/database-route.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.test.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.ts"
  - "apps/web/src/features/projects/open-project-reference.test.ts"
  - "apps/web/src/features/projects/open-project-reference.ts"
  - "docs/agent-guide/databases.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(projects): open a database row from Referenced by at the row

[#12768](https://github.com/macro-inc/macro/pull/12768), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Opening a database row from a project's **Referenced by** opened its database but not the row. `openWithSplit` drops a content's `params`. An in-place open can't reach the database through its block handle either, because the orchestrator deregisters a block opened in place over the project pane right after it mounts, while the block stays on screen.

## Fix

- The database route search (`database-detail`) and a database link's query keys (`DATABASE_LINK_PARAMS`) take `rowId` beside `tableId` and `viewId`. When the route names a row, the database selects its table and shows the row through the path a related-record link takes (`openRelated`). The row is highlighted where the table shows it, or opened as a record when the view doesn't show it. The route then clears, so a reload doesn't reopen it. A row that no longer exists leaves the table open. A shared `/app/database/<id>?tableId=…&rowId=…` link opens at the row as well.
- Referenced by opens a database row through that route search, so it lands on the row in place (a click on desktop, every tap on a phone), in a new split, and in a split already showing the database.
- The agent guides (databases, navigation, tasks) describe the row link.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts`
- `apps/web/src/features/block-database/primitives/view-selection.test.ts`
- `apps/web/src/features/projects/open-project-reference.test.ts`

## Prior art

_not recorded_
