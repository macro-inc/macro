---
pr: 2582
title: "fix:  cmd+f hotkey for collapsed search state"
date: 2026-04-15
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/split-layout/components/CollapsibleHeaderItem.tsx"
  - "js/app/packages/block-channel/component/Top.tsx"
severity: user-facing
source: enriched
---

# fix:  cmd+f hotkey for collapsed search state

[#2582](https://github.com/macro-inc/macro/pull/2582), merged 2026-04-15.

## Symptom

Command-F did not expand collapsed search in the list view.

## Root cause

`SoupView` did not register a split-level shortcut for the collapsed state.

## Fix

Track the collapsed search state and register Command-F to expand the narrow search UI. Render the active branch lazily in `CollapsibleHeaderItem.tsx` and register the search bar shortcut additively.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
