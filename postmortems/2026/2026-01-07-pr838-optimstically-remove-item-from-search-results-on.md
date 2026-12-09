---
pr: 838
title: "fix: optimstically remove item from search results on delete"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/queries/dss.ts"
severity: user-facing
source: enriched
---

# fix: optimstically remove item from search results on delete

[#838](https://github.com/macro-inc/macro/pull/838), merged 2026-01-07.

## Symptom

Deleting an item from the Soup search context menu could leave it in the results. Refetching could reshuffle the visible results.

## Root cause

`createBulkDeleteDssItemsMutation` in `queries/dss.ts` updated only the infinite Soup query and assumed each cached item exposed a top-level ID.

## Fix

The mutation derives IDs from the Soup and search response shapes and removes matching entries from both caches. It snapshots the previous data and restores it on mutation failure.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
