---
pr: 589
title: "fix(styles): dialog styles, bracket fixes, share contrast, scroll container"
date: 2025-12-15
area: "styles"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/app/component/command/Konsole.tsx"
  - "js/app/packages/app/component/command/KonsoleFilter.tsx"
  - "js/app/packages/app/component/command/state.ts"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-channel/component/ParticipantManager.tsx"
  - "js/app/packages/block-channel/component/UserItem.tsx"
  - "js/app/packages/core/component/BozzyBracket.tsx"
  - "js/app/packages/core/component/ClippedPanel.tsx"
  - "js/app/packages/core/component/ScrollContainer.tsx"
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(styles): dialog styles, bracket fixes, share contrast, scroll container

[#589](https://github.com/macro-inc/macro/pull/589), merged 2025-12-15.

## Symptom

The share button had more contrast than intended.

## Root cause

_not recorded_

## Fix

`Konsole.tsx` and `ParticipantManager.tsx` use `ClippedPanel`, and `KonsoleFilter.tsx` uses `SegmentedControl` with the active category names. The diff also updates bracket and share-button styles and adds `js/app/packages/core/component/ScrollContainer.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
