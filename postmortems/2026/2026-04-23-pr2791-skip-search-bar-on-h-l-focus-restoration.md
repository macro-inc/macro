---
pr: 2791
title: "fix(split-layout): skip search bar on H/L focus restoration"
date: 2026-04-23
area: "split-layout"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
severity: user-facing
source: enriched
---

# fix(split-layout): skip search bar on H/L focus restoration

[#2791](https://github.com/macro-inc/macro/pull/2791), merged 2026-04-23.

## Symptom

Returning to a search split with Shift+H or Shift+L moved focus into its search input.

## Root cause

The focus tracker in `SplitLayout.tsx` recorded the autofocus from the search bar as the split's last focused child.

## Fix

Skip elements inside a `data-no-focus-restore` subtree in `createSplitFocusTracker`. Add the marker to the wrapper in `soup-view-search-bar.tsx` so explicit search focus still works.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
