---
pr: 973
title: "fix(tasks): remove hard dependency on blockId in PropertyLabel"
date: 2026-01-13
area: "tasks"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/panel/PropertyLabel.tsx"
severity: user-facing
source: backfilled
---

# fix(tasks): remove hard dependency on blockId in PropertyLabel

[#973](https://github.com/macro-inc/macro/pull/973), merged 2026-01-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

I accidentally added a `useBlockId` in my previous pr not knowing this was used outside of md-block labels.

Switched it to use `useMaybeBlockId` and just return on the one blockId requiring feature, which you can't access from create task menu anyway.


Would be nice if this was fully decoupled from the block however.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
