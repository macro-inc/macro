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
source: backfilled
---

# fix(split-layout): skip search bar on H/L focus restoration

[#2791](https://github.com/macro-inc/macro/pull/2791), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The split focus tracker records the last-focused child per split and refocuses it when the split is re-activated via Shift+H/L. The search bar auto-focuses on mount, so it got recorded as the split's last-focused child — every H/L back into the search split yanked focus into the search input.
- Add a generic `data-no-focus-restore` opt-out on the split tracker and apply it to the search bar wrapper. Explicit focus paths (click, Cmd+F, `/` hotkey, mount-time `autoFocus`) still work; H/L split navigation no longer restores focus to the search bar.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
