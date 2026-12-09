---
pr: 171
title: "fix(layout): layoutManager shouldn't default create on reconcile"
date: 2025-11-17
area: "layout"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix(layout): layoutManager shouldn't default create on reconcile

[#171](https://github.com/macro-inc/macro/pull/171), merged 2025-11-17.

## Symptom

Reconciling the split layout could insert an extra default split when removing the last old split.

## Root cause

 `reconcileSplits` in `layoutManager.ts` called `removeSplit`, which inserts a default split whenever the removal leaves the layout empty.

## Fix

 `removeSplit` accepts `createNewOnEmpty`, which defaults to true. `reconcileSplits` passes false so it can remove obsolete splits without creating a placeholder.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
