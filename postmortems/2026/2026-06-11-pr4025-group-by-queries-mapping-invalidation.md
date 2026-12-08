---
pr: 4025
title: "fix(soup): group by queries mapping, invalidation, consolidation, and other issues"
date: 2026-06-11
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/create-grouped-soup-queries.ts"
  - "js/app/packages/app/component/next-soup/soup-view/create-infinite-queries.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitPanel.tsx"
  - "js/app/packages/queries/soup/items.ts"
severity: user-facing
source: enriched
---

# fix(soup): group by queries mapping, invalidation, consolidation, and other issues

[#4025](https://github.com/macro-inc/macro/pull/4025), merged 2026-06-11.

## Symptom

Switching the Soup group-by field could briefly show rows for the previous grouping. Task filters could also disappear when switching tabs.

## Root cause

`soup-view-context.tsx` retained the previous rows when initial data was absent, and existing group queries were not refetched when the initial grouped page changed. The tab preservation list omitted Tasks.

## Fix

The grouped query logic clears stale initial data, invalidates or refetches affected groups when initial pages change, and narrows reactive reads used to derive rows. `soup-view-tabs.tsx` preserves filters for Tasks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3980](https://github.com/macro-inc/macro/pull/3980): previously changed frontend grouped Soup queries and performance.
