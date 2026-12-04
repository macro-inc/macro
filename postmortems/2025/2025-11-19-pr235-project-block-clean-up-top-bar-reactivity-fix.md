---
pr: 235
title: "fix: project block clean up + top bar reactivity fix"
date: 2025-11-19
area: "repo"
crates: []
paths:
  - "js/app/packages/block-project/component/Block.tsx"
  - "js/app/packages/block-project/component/Breadcrumb.tsx"
  - "js/app/packages/block-project/component/FilterBar.tsx"
  - "js/app/packages/block-project/component/FolderSelector.tsx"
  - "js/app/packages/block-project/component/GridView.tsx"
  - "js/app/packages/block-project/component/ProjectCreateMenu.tsx"
  - "js/app/packages/block-project/component/SelectionAction.tsx"
  - "js/app/packages/block-project/component/TopBar.tsx"
  - "js/app/packages/block-project/component/TrashBar.tsx"
  - "js/app/packages/block-project/component/ViewSelector.tsx"
  - "js/app/packages/block-project/component/ViewSizeSelector.tsx"
  - "js/app/packages/block-project/isSpecial.ts"
  - "js/app/packages/block-project/signal/project.ts"
  - "js/app/packages/block-project/signal/selectedItems.ts"
  - "js/app/packages/block-project/signal/view.ts"
severity: user-facing
source: enriched
---

# fix: project block clean up + top bar reactivity fix

[#235](https://github.com/macro-inc/macro/pull/235), merged 2025-11-19.

## Symptom

The project top bar could show stale project metadata.

## Root cause

`TopBar.tsx` read the separate `projectSignal` for the ID, name, and owner in the header and file actions.

## Fix

Use the current block ID and derive the name and owner from `projectBlockDataSignal`. Share `getIsSpecialProject` between the block and toolbar to gate actions for root and trash, and remove unused project controls and signals.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
