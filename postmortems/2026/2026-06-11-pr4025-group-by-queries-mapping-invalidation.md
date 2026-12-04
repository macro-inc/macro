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
source: backfilled
---

# fix(soup): group by queries mapping, invalidation, consolidation, and other issues

[#4025](https://github.com/macro-inc/macro/pull/4025), merged 2026-06-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fix task filters not preserving across tabs correctly
- Fix foreign entities not rendering
- Move soup view context provider inside Suspense boundary
- Fix stale initial data persisting across different group by changes causing invalid data to be shown for a different group by field
- Update group queries invalidation/refetch when initial page changes and updates tracking reads to avoid rerunning the rows memo too frequently

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
