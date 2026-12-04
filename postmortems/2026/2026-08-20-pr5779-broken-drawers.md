---
pr: 5779
title: "fix(mobile): broken drawers"
date: 2026-08-20
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitFileMenu.tsx"
  - "apps/web/src/features/block-calendar/components/SelectedEventDetails.tsx"
  - "apps/web/src/features/next-soup/soup-view/SoupEntityActionDrawer.tsx"
severity: user-facing
source: backfilled
---

# fix(mobile): broken drawers

[#5779](https://github.com/macro-inc/macro/pull/5779), merged 2026-08-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In #5751 we made the mobile drawers scrollable, with their sizing set by `flex-1`. This caused them to collapse to their minimum height. They instead needed `flex-auto`. This is a quick fix, we will be making this less fragile in a separate PR.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
