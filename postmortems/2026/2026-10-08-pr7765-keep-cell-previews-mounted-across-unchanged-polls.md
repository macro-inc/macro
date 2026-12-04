---
pr: 7765
title: "fix(databases): keep cell previews mounted across unchanged polls"
date: 2026-10-08
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/pipeline-data.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.preview.test.tsx"
  - "apps/web/src/features/database/components/grid-cell.tsx"
  - "apps/web/src/features/database/queries/api-source.ts"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): keep cell previews mounted across unchanged polls

[#7765](https://github.com/macro-inc/macro/pull/7765), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pipelines poll every 5 seconds. Each poll rebuilt the row and column objects, even when the data had not changed. `TextCell` read `props.value` and `props.column` directly inside the JSX that calls `renderMentionValue` / `renderTextValue`. So every poll re-ran those renderers, which remounted every company preview and requested it again.

- **`TextCell`:** wraps the cell value in `createMemo(() => props.value)` and reads it everywhere. Previews rerender only when the value actually changes.
- **Schema query:** adds `reconcile: 'id'`. TanStack's structural sharing did not keep column identity across a refetch, so text cells re-ran `renderTextValue` on every poll.

## How it was found

_not recorded_

## Prevention

- `grid-cell.preview.test.tsx`: refreshed rows that reference the same company keep their preview mounted. 123 cells with 103 unique companies stay at 3 preview batches across 5 refreshes. On `main` they reached 13.
- `pipeline-data.test.tsx`: columns keep their identity after a background refresh. This test fails without `reconcile: 'id'`.
- `bunx vitest run src/features/database src/features/crm`: 702 passed.
- `just check`: passed.
- Not exercised against a live pipeline in a browser.

## Prior art

_not recorded_
