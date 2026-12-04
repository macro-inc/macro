---
pr: 5800
title: "fix(mobile): nav chrome sizing"
date: 2026-08-20
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileDockIsland.tsx"
  - "apps/web/src/components/app/mobile/MobileDockRow.tsx"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.tsx"
  - "apps/web/src/components/app/mobile/MobileTouchMenu.css"
  - "apps/web/src/components/app/mobile/MobileTouchMenu.tsx"
  - "apps/web/src/components/app/mobile/PillTabs.tsx"
  - "apps/web/src/components/app/mobile/float-regions/FloatRegionHost.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/mobile-filter-drawer.tsx"
  - "apps/web/src/index.css"
severity: user-facing
source: backfilled
---

# fix(mobile): nav chrome sizing

[#5800](https://github.com/macro-inc/macro/pull/5800), merged 2026-08-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Maintains the mobile dock sizing even when user's have changed their phone text sizes. We refactor `MobileTouchMenu` to be more composable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
