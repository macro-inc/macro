---
pr: 4868
title: "fix(mobile): improve mobile split activation gate"
date: 2026-07-15
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/mobile/MobileSplitContainer.tsx"
  - "apps/web/src/components/app/split-layout/mobile/createMobileSwipeLayout.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
severity: user-facing
source: enriched
---

# fix(mobile): improve mobile split activation gate

[#4868](https://github.com/macro-inc/macro/pull/4868), merged 2026-07-15.

## Symptom

The hidden background split could become active on mobile.

## Root cause

`createSplitFocusTracker` considered all splits, and `activateSplit` accepted excluded targets.

## Fix

Track focus only for visible splits and reject activation of excluded splits. The mobile swipe layout promotes a split before activating it.

## How it was found

_not recorded_

## Prevention

Added excluded-split activation and mobile forward/swipe-back cases in `split-layout/tests/layoutManager.test.ts`.

## Prior art

None found.
