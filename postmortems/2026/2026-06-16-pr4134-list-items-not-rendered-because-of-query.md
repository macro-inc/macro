---
pr: 4134
title: "fix(soup): list items not rendered because of query cancellation"
date: 2026-06-16
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/queries/soup/normalized-cache/operations.ts"
severity: user-facing
source: backfilled
---

# fix(soup): list items not rendered because of query cancellation

[#4134](https://github.com/macro-inc/macro/pull/4134), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

If you had a split open for a block that performed a optimistic soup update on mount via the `optimisticUpdateSoupEntity` or other helpers, the query cancellation would break the soup query and prevent it from running the dependent memos needed to display the items. 

This PR changes it to only cancel queries with data so that any pending queries that may have fetched data but are still considered in the "fetching" state are not cancelled and are allowed to resolve.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
