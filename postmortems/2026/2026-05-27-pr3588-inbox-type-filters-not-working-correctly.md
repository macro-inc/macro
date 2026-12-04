---
pr: 3588
title: "fix(soup): inbox type filters not working correctly"
date: 2026-05-27
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/filter-store/compile.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/index.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/query-store.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/unified-filter-dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(soup): inbox type filters not working correctly

[#3588](https://github.com/macro-inc/macro/pull/3588), merged 2026-05-27.

## Symptom

Inbox type filters did not toggle correctly for the active Inbox tab.

## Root cause

In `unified-filter-dropdown.tsx`, Inbox type options used the generic toggle path without rebuilding the tab preset.

## Fix

The dropdown rebuilds that query from `getViewPreset` for the active tab. An added option merges a compiled query with its targets excluded from defaults, and removing it restores the preset.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
