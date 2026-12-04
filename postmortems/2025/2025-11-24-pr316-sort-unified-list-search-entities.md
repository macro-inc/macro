---
pr: 316
title: "fix: sort unified list search entities"
date: 2025-11-24
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx"
severity: user-facing
source: enriched
---

# fix: sort unified list search entities

[#316](https://github.com/macro-inc/macro/pull/316), merged 2025-11-24.

## Symptom

Unified-list search results appeared in inconsistent order.

## Root cause

The search branch of `createUnifiedInfiniteList` in `js/app/packages/macro-entity/src/components/UnifiedInfiniteList.tsx` returned the merged entities without applying its search comparator.

## Fix

Apply `toSorted(sortEntitiesForSearch)` in the search branch. The comparator puts channels first and then prefers local results within each group.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#93](https://github.com/macro-inc/macro/pull/93): addressed reactivity in the same unified list’s entity sorting.
