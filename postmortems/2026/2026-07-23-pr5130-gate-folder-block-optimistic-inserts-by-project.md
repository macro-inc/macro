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
source: enriched
---

# fix(next-soup): gate folder block optimistic inserts by project membership

[#5130](https://github.com/macro-inc/macro/pull/5130), merged 2026-07-23.

## Symptom

Creating or opening a task outside an open folder could briefly insert it into that folder's list.

## Root cause

The folder's optimistic and websocket insert filter in `soup-view-context.tsx` checked the active view filters but lacked the folder's project scope.

## Fix

`block-project/component/Block.tsx` adds a membership predicate for regular folders. `query-filters.ts` compares document and chat project IDs and child-folder parent IDs against the open folder.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/filters/query-filters.test.ts` covers membership by entity type, and `apps/web/src/lib/queries/soup/normalized-cache/operations.test.ts` covers folder-cache inserts.

## Prior art

- [#5106](https://github.com/macro-inc/macro/pull/5106): Earlier use of a query gate to keep optimistic inserts out of unrelated list widgets.
