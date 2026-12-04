---
pr: 336
title: "fix(splits): limit split creation based on size"
date: 2025-11-25
area: "splits"
crates: []
paths:
  - "js/app/packages/app/component/dock/Dock.tsx"
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
  - "js/app/packages/core/component/EntityIcon.tsx"
  - "js/app/packages/core/component/Resize/Resize.tsx"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: enriched
---

# fix(splits): limit split creation based on size

[#336](https://github.com/macro-inc/macro/pull/336), merged 2025-11-25.

## Symptom

The dock and the Create New Split keyboard shortcut could open another split even when there was insufficient layout space.

## Root cause

`Dock.tsx` and `SplitLayout.tsx` called `createNewSplit` directly and the split manager had no access to the resize zone's `canFit` check.

## Fix

Have `Resize.Zone` expose its context via `captureResizeCtx` and store it in the split manager in `layoutManager.ts`. The dock action and keyboard shortcut now check that a split with a minimum size of `400` fits when the resize context is available.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
