---
pr: 7392
title: "fix(databases): consolidate UI ops and synchronize created schema"
date: 2026-10-02
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/component/AddColumnMenu.test.tsx"
  - "apps/web/src/features/block-database/component/DatabaseGrid.tsx"
  - "apps/web/src/features/block-database/component/TableTabs.test.tsx"
  - "apps/web/src/features/block-database/component/TableTabs.tsx"
  - "apps/web/src/features/block-database/queries/column-schema.test.ts"
  - "apps/web/src/features/block-database/queries/column-schema.ts"
  - "apps/web/src/features/block-database/queries/columns.test.ts"
  - "apps/web/src/features/block-database/queries/columns.ts"
  - "apps/web/src/features/block-database/queries/delete-table.ts"
  - "apps/web/src/features/block-database/queries/detail-cache.ts"
  - "apps/web/src/features/block-database/queries/options.ts"
  - "apps/web/src/features/block-database/queries/rename-column.test.ts"
  - "apps/web/src/features/block-database/queries/rename-column.ts"
  - "apps/web/src/features/block-database/queries/rename-table.test.ts"
  - "apps/web/src/features/block-database/queries/rename-table.ts"
  - "apps/web/src/features/block-database/queries/reorder-tables.test.ts"
  - "apps/web/src/features/block-database/queries/reorder-tables.ts"
  - "apps/web/src/features/block-database/queries/table-rows.test.tsx"
  - "apps/web/src/features/block-database/queries/views.test.ts"
  - "apps/web/src/features/block-database/queries/views.ts"
  - "apps/web/src/lib/queries/storage/databases.test.ts"
  - "apps/web/src/lib/queries/storage/databases.ts"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): consolidate UI ops and synchronize created schema

[#7392](https://github.com/macro-inc/macro/pull/7392), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Table and column mutations now use `applyDatabaseOps` directly, removing the separate operation-to-cache replay layer and redundant mutation helpers. The shared path publishes commits, advances cached versions, and refreshes the affected catalog.

Ordinary edits return after commit. New columns and standalone option creation wait for their catalog data so header focus and board creation can safely use it. Cell writes that mint options refresh in the background, and view edits/card moves avoid redundant catalog reads. A failed refresh never reports a committed write as failed.

UI workflows retain optimistic names, column order, and deletions. Refused writes restore the previous state when no newer update has intervened.

Validation: affected frontend suites, full TypeScript, `just check`, five review categories, and Chromium workflows passed. Latest cache/row/view regression run: 56 tests. Browser coverage includes delayed catalog refresh, table rename/delete, and new-column focus; network transports were mocked. Follow-up to #7353.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/component/AddColumnMenu.test.tsx`
- `apps/web/src/features/block-database/component/TableTabs.test.tsx`
- `apps/web/src/features/block-database/queries/column-schema.test.ts`
- `apps/web/src/features/block-database/queries/columns.test.ts`
- `apps/web/src/features/block-database/queries/rename-column.test.ts`
- `apps/web/src/features/block-database/queries/rename-table.test.ts`
- `apps/web/src/features/block-database/queries/reorder-tables.test.ts`
- `apps/web/src/features/block-database/queries/table-rows.test.tsx`
- `apps/web/src/features/block-database/queries/views.test.ts`
- `apps/web/src/lib/queries/storage/databases.test.ts`

## Prior art

_not recorded_
