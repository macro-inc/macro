---
pr: 210
title: "fix(split): align tab-numbers-baseline"
date: 2025-11-18
area: "split"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitTabs.tsx"
severity: user-facing
source: enriched
---

# fix(split): align tab-numbers-baseline

[#210](https://github.com/macro-inc/macro/pull/210), merged 2025-11-18.

## Symptom

The numbers in the split tabs were vertically centered against the adjacent content.

## Root cause

`SplitTabs` in `SplitTabs.tsx` used `items-center` on the flex row containing the tab number.

## Fix

`SplitTabs.tsx` changes that row to `items-baseline`. This aligns the tab number with the baseline of the adjacent content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
