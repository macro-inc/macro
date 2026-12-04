---
pr: 2204
title: "fix(soup): derive tab keyboard nav order from visual tab list"
date: 2026-03-26
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-view-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(soup): derive tab keyboard nav order from visual tab list

[#2204](https://github.com/macro-inc/macro/pull/2204), merged 2026-03-26.

## Symptom

Tab and Shift+Tab could move through Soup view tabs in a different order from the displayed tabs.

## Root cause

`getTabKeys` in `use-soup-view-hotkeys.ts` used the key order of `VIEW_TAB_PRESETS`, while rendering used `VIEW_TAB_LISTS`.

## Fix

`getTabKeys` checks that the current view has tabs and maps values from `VIEW_TAB_LISTS`. Keyboard navigation and rendering now read the same ordered list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
