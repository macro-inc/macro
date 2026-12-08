---
pr: 3299
title: "fix(ui): toolip portal issues with items that mount / onmount on hover"
date: 2026-05-15
area: "ui"
crates: []
paths:
  - "js/app/packages/ui/components/Tooltip.tsx"
severity: user-facing
source: enriched
---

# fix(ui): toolip portal issues with items that mount / onmount on hover

[#3299](https://github.com/macro-inc/macro/pull/3299), merged 2026-05-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ui/components/Tooltip.tsx` now sets `ignoreSafeArea`, uses a 400 ms open delay, and closes with no delay. Remove the controlled open value based on `tooltipsEnabled`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
