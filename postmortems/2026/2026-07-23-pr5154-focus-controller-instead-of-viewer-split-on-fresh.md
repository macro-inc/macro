---
pr: 5154
title: "fix(split-layout): focus Controller instead of Viewer Split on fresh load"
date: 2026-07-23
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/splitFocusTracker.test.ts"
severity: user-facing
source: enriched
---

# fix(split-layout): focus Controller instead of Viewer Split on fresh load

[#5154](https://github.com/macro-inc/macro/pull/5154), merged 2026-07-23.

## Symptom

On a fresh load of a restored Preview Pair, keyboard focus could land in the Viewer Split.

## Root cause

The focus tracker replayed the final `Insert` event, which targeted the Viewer even after the Controller was activated.

## Fix

Extract the tracker to `splitFocusTracker.ts` and redirect Insert-event focus through `controllerOf(splitId)`. A Viewer insert now focuses its Controller.

## How it was found

_not recorded_

## Prevention

`splitFocusTracker.test.ts` exercises fresh-load focus redirection for a Preview Pair.

## Prior art

None found.
