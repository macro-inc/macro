---
pr: 280
title: "fix(splits): fix no focused split after close first"
date: 2025-11-24
area: "splits"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/SplitLayout.tsx"
severity: user-facing
source: enriched
---

# fix(splits): fix no focused split after close first

[#280](https://github.com/macro-inc/macro/pull/280), merged 2025-11-24.

## Symptom

Closing the first split could leave the layout without a focused split even when another
split remained.

## Root cause

`findNextSplitToActivate` in `SplitLayout.tsx` treated index zero as evidence that the
closed split was the only one.

## Fix

`js/app/packages/app/component/split-layout/SplitLayout.tsx` now takes the remaining
split at index zero when the first split closes. For other positions, the focus tracker
still chooses the split immediately to the left.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
