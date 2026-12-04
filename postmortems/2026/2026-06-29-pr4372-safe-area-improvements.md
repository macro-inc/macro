---
pr: 4372
title: "fix(mobile): safe area improvements"
date: 2026-06-29
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitDrawer.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitDrawerContext.tsx"
  - "js/app/packages/app/component/split-layout/components/SplitPanel.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/core/mobile/safeAreaInsets.ts"
severity: user-facing
source: enriched
---

# fix(mobile): safe area improvements

[#4372](https://github.com/macro-inc/macro/pull/4372), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

`safeAreaInsets.ts` cached insets inferred from a temporary element, and the list and drawer obtained their top offset through different fallback paths.

## Fix

`safeAreaInsets.ts` reads the computed root `--safe-*` properties defined in `index.css`. `SplitDrawer.tsx` reads its top offset from the split panel, while the list in `soup-view.tsx` uses its mobile spacer measurement.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
