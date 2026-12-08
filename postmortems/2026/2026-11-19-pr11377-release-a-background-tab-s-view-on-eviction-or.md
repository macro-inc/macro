---
pr: 11377
title: "fix(split-layout): release a background tab's view on eviction or close"
date: 2026-11-19
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/parked-split-discard.test.ts"
  - "apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx"
severity: user-facing
source: enriched
---

# fix(split-layout): release a background tab's view on eviction or close

[#11377](https://github.com/macro-inc/macro/pull/11377), merged 2026-11-19.

## Symptom

Closing or evicting a background tab could keep its view and DOM alive.

## Root cause

In `layoutManager.ts`, `dropSplit` returned for splits outside the open list, even when an unretained pane was parked.

## Fix

Discard cleanup now forgets parked splits and their state. `SplitLayout.tsx` updates panel references when retained panes change.

## How it was found

_not recorded_

## Prevention

`split-layout/tests/parked-split-discard.test.ts` and `tab-layout/tests/tab-layers.test.tsx` cover parked pane eviction and removal.

## Prior art

- [#9441](https://github.com/macro-inc/macro/pull/9441): Introduced the parked background tab behavior.
