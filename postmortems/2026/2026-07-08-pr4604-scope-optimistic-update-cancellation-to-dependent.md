---
pr: 4604
title: "fix(soup): scope optimistic-update cancellation to dependent queries"
date: 2026-07-08
area: "soup"
crates: []
paths:
  - "js/app/packages/queries/soup/normalized-cache/operations.cancellation.test.ts"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: enriched
---

# fix(soup): scope optimistic-update cancellation to dependent queries

[#4604](https://github.com/macro-inc/macro/pull/4604), merged 2026-07-08.

## Symptom

A folder could show stale contents after items were moved into it and it was later reopened.

## Root cause

`optimisticUpdateSoupEntity` called `cancelSoupQueries` before each optimistic patch. Tracking the folder open could cancel its unrelated contents refetch on mount.

## Fix

`normalized-cache/operations.ts` cancels only dependent Soup query keys whose queries already have data. The destination folder's unrelated refetch can finish.

## How it was found

_not recorded_

## Prevention

`js/app/packages/queries/soup/normalized-cache/operations.cancellation.test.ts` adds coverage for scoped cancellation during optimistic patches.

## Prior art

- [#4464](https://github.com/macro-inc/macro/pull/4464): invalidated the destination folder when items moved into it.
