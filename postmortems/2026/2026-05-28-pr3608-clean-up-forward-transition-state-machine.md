---
pr: 3608
title: "fix(mobile): clean up forward transition state machine"
date: 2026-05-28
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/app/component/split-layout/mobile/MobileSplitContainer.tsx"
  - "js/app/packages/app/component/split-layout/mobile/createMobileForwardAnimation.ts"
  - "js/app/packages/app/component/split-layout/mobile/createMobileSplitMotion.ts"
  - "js/app/packages/app/component/split-layout/mobile/createMobileSwipeLayout.ts"
severity: user-facing
source: enriched
---

# fix(mobile): clean up forward transition state machine

[#3608](https://github.com/macro-inc/macro/pull/3608), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

`createMobileForwardAnimation` waited for incoming panel refs to report that the panel had mounted before it scheduled animation frames.

## Fix

`MobileSplitContainer.tsx` replaces `MobileSwipeBackContainer` in `SplitLayout.tsx`. `createMobileForwardAnimation.ts` schedules the forward animation directly and adds a completion timeout that is cleared during cleanup.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
