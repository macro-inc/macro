---
pr: 10767
title: "fix(databases): open a database on the table or view a link names"
date: 2026-11-14
area: "databases"
crates:
  - "sdk"
  - "sdk-mcp"
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/block-database/database-route.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.test.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/databases.md"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/src/entities/databases/namespace.ts"
  - "packages/sdk/src/entities/databases/table.ts"
  - "packages/sdk/src/entities/databases/view.ts"
  - "packages/sdk/tests/databases.test.ts"
severity: user-facing
source: backfilled
---

# fix(databases): open a database on the table or view a link names

[#10767](https://github.com/macro-inc/macro/pull/10767), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

An agent that built a table and views could only link the database, and the database opened on its first tab (often an empty "Table 1") rather than what the agent pointed at.

## Fix

- SDK: `DatabaseTable.webUrl()` and `DatabaseView.webUrl()` return the database URL with `tableId` and `viewId`; their JSON carries the link. The databases guide tells agents to link the table or view they built.
- Web: the database page follows `?tableId=…&viewId=…` over the remembered selection (`followLinkedLocation`); a link without a view keeps the table's remembered view.

The present guidance in #10765 points agents at these links.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts`
- `apps/web/src/features/block-database/primitives/view-selection.test.ts`
- `packages/sdk/tests/databases.test.ts`

## Prior art

_not recorded_
