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
source: enriched
---

# fix(mobile): nav chrome sizing

[#5800](https://github.com/macro-inc/macro/pull/5800), merged 2026-08-20.

## Symptom

Changing the phone's text size changed the dimensions of the mobile dock.

## Root cause

Dock sizing was coupled to the root font scale.

## Fix

Use shared mobile chrome size properties for dock controls and icons. Refactor `MobileTouchMenu` into composable triggers, content, and items so callers can apply those dimensions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#5239](https://github.com/macro-inc/macro/pull/5239): It addressed root font scaling effects in the app.
