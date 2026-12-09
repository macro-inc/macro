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
source: enriched
---

# fix(soup): expand find bar in narrow split via SplitHeaderRight

[#3275](https://github.com/macro-inc/macro/pull/3275), merged 2026-05-14.

## Symptom

The expanded Soup find bar could not fill the available space in a narrow split.

## Root cause

The bar was nested in `SplitHeaderLeft`, which did not grow, so its flex child had no additional space to consume.

## Fix

`soup-view.tsx` renders the expanded search bar in the growing `SplitHeaderRight`. `SoupSearchbar` dismisses the empty bar when focus leaves it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2582](https://github.com/macro-inc/macro/pull/2582): Added keyboard access to the collapsed search state.
- [#3142](https://github.com/macro-inc/macro/pull/3142): Changed the split-header search layout.
