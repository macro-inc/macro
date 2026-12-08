---
pr: 5317
title: "fix: resize solver in the age of preview splits"
date: 2026-07-30
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/lib/core/component/Resize/Resize.tsx"
  - "apps/web/src/lib/core/component/Resize/solver.test.ts"
  - "apps/web/src/lib/core/component/Resize/solver.ts"
  - "apps/web/src/lib/core/component/Resize/types.ts"
severity: user-facing
source: enriched
---

# fix: resize solver in the age of preview splits

[#5317](https://github.com/macro-inc/macro/pull/5317), merged 2026-07-30.

## Symptom

A document beside a two-panel preview pair received about one third of the available space. Opening or closing previews also shifted unrelated splits.

## Root cause

The resize solver allocated shares per panel, counting a preview controller and viewer as two independent units.

## Fix

Pass the controller ID as `shareGroup` for both preview panels in `SplitLayout.tsx`. Allocate and redistribute by group in `Resize/solver.ts` so a preview can split the controller's existing footprint.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/Resize/solver.test.ts` exercises grouped panel allocation and redistribution.

## Prior art

None found.
