---
pr: 3398
title: "fix(soup): hoist group helpers above rows memo to avoid TDZ"
date: 2026-05-20
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): hoist group helpers above rows memo to avoid TDZ

[#3398](https://github.com/macro-inc/macro/pull/3398), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`rows = createMemo(...)` was declared before `buildGroupMeta` and `groupQueries` but called both in its body. `createMemo` runs synchronously on creation — when TanStack Query had cached `itemsQuery.data.groups` and `activeGroupId` was restored, the initial run took the grouped branch and threw `Cannot access 'v' before initialization`, tearing down the `SoupViewContextProvider` subtree. Hoisted the group helpers above the `rows` memo.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
