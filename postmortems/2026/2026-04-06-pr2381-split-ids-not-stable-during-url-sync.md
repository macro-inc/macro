---
pr: 2381
title: "fix(splits): split ids not stable during url sync"
date: 2026-04-06
area: "splits"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: backfilled
---

# fix(splits): split ids not stable during url sync

[#2381](https://github.com/macro-inc/macro/pull/2381), merged 2026-04-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes an issue where the splits ids were not stable after a call to `reconcileSplits` from url sync which was causing issues with resize panels and split panels being recreated unnecessarily. 

Only the contents of the split changed, the split ids did not need to be regenerated for layouts that remained the same between navigation.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
