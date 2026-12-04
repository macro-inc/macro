---
pr: 5130
title: "fix(next-soup): gate folder block optimistic inserts by project membership"
date: 2026-07-23
area: "next-soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-project/component/Block.tsx"
  - "apps/web/src/features/next-soup/filters/query-filters.test.ts"
  - "apps/web/src/features/next-soup/filters/query-filters.ts"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts"
severity: user-facing
source: backfilled
---

# fix(next-soup): gate folder block optimistic inserts by project membership

[#5130](https://github.com/macro-inc/macro/pull/5130), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Creating or opening a task outside an open folder made it flash into that folder's contents until the server refetch corrected it, because the folder's soup view gated cache inserts only by active filters, not project membership. Adds a project-membership itemFilter (projectId for docs/chats, parentId for child folders) applied to regular folders.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/filters/query-filters.test.ts`
- `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts`

## Prior art

_not recorded_
