---
pr: 2649
title: "fix[mobile]: soup create button"
date: 2026-04-17
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-mobile-create-button.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/split-layout/mobile/MobileSwipeBackContainer.tsx"
  - "js/app/packages/block-theme/utils/themeUtils.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: soup create button

[#2649](https://github.com/macro-inc/macro/pull/2649), merged 2026-04-17.

## Symptom

_not recorded_

## Root cause

The mobile dock owned the entity-list creation controls.

## Fix

`MobileDock.tsx` removes the create control, and `soup-view.tsx` renders `SoupViewMobileCreateButton` using the active list view. `MobileSwipeBackContainer.tsx` also updates mobile slot layering and pointer behavior.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
