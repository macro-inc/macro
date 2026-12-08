---
pr: 1626
title: "fix: insert soup optimistic filters (type + id only)"
date: 2026-02-21
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filters.ts"
  - "js/app/packages/app/component/next-soup/search-context.tsx"
  - "js/app/packages/queries/soup/items.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix: insert soup optimistic filters (type + id only)

[#1626](https://github.com/macro-inc/macro/pull/1626), merged 2026-02-21.

## Symptom

Optimistic Soup inserts could appear in lists whose item type or ID filters excluded them.

## Root cause

The cache operation in `queries/soup/normalized-cache/operations.ts` inserted items without applying the active request filters.

## Fix

Pass an insert predicate through `useSoupItemsQuery` and apply it in the normalized cache insertion path. Use `filterSoupItemByRequestBody` to match the requested IDs for each entity type.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
