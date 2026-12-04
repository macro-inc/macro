---
pr: 171
title: "fix(layout): layoutManager shouldn't default create on reconcile"
date: 2025-11-17
area: "layout"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: backfilled
---

# fix(layout): layoutManager shouldn't default create on reconcile

[#171](https://github.com/macro-inc/macro/pull/171), merged 2025-11-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`reconcileSplits` is calling `removeSplit` which defaults to inserting a new default split on empty. This makes sense
for when invoked from the ui, but not durign reconcile.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
