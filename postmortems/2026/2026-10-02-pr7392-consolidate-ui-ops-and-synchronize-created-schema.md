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
source: enriched
---

# fix(databases): consolidate UI ops and synchronize created schema

[#7392](https://github.com/macro-inc/macro/pull/7392), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

Database table and column helpers replayed operations into the cache separately from the shared commit path. Newly created schema could be needed by the UI before the catalog refresh landed.

## Fix

Route mutations through `applyDatabaseOps` in `lib/queries/storage/databases.ts` and publish commits and versions there. Wait for catalog data for new columns and standalone options, while retaining optimistic UI and version-aware rollback.

## How it was found

_not recorded_

## Prevention

Update database mutation and cache tests, including `databases.test.ts`, `AddColumnMenu.test.tsx`, and `TableTabs.test.tsx`.

## Prior art

- [#7353](https://github.com/macro-inc/macro/pull/7353): Earlier database mutation and synchronization work followed up by this change.
