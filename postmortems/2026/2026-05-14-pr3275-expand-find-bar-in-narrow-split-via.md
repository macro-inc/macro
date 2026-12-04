---
pr: 3275
title: "fix(soup): expand find bar in narrow split via SplitHeaderRight"
date: 2026-05-14
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): expand find bar in narrow split via SplitHeaderRight

[#3275](https://github.com/macro-inc/macro/pull/3275), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The narrow-split search bar lived inside `SplitHeaderLeft`, which has `shrink` but no `grow`, so `flex-1` on its child couldn't actually consume free space. Move the expanded narrow bar into `SplitHeaderRight` (which has `grow shrink`), leaving the title alone on the left.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
