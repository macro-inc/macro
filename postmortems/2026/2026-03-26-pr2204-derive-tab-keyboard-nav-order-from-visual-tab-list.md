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
source: backfilled
---

# fix(soup): derive tab keyboard nav order from visual tab list

[#2204](https://github.com/macro-inc/macro/pull/2204), merged 2026-03-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Tab/Shift+Tab keyboard navigation between soup view tabs (e.g. email tabs) was using `Object.keys()` on `VIEW_TAB_PRESETS` to determine order, while the visual tab order comes from `VIEW_TAB_LISTS`. These two sources could silently go out of sync.
- Changed `getTabKeys()` in `use-soup-view-hotkeys.ts` to derive tab order from `VIEW_TAB_LISTS` instead, making it the single source of truth for both visual and keyboard tab ordering.
- Exported `TabbedListView` type and added a type guard for clean narrowing.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
