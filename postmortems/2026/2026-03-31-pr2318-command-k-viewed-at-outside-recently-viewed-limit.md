---
pr: 2318
title: "fix: command k viewed at outside recently viewed limit"
date: 2026-03-31
area: "repo"
crates: []
paths:
  - "js/app/packages/core/internal/trackBlockOpened.ts"
  - "js/app/packages/queries/soup/recently-viewed.ts"
severity: user-facing
source: backfilled
---

# fix: command k viewed at outside recently viewed limit

[#2318](https://github.com/macro-inc/macro/pull/2318), merged 2026-03-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

ensures item is in recently viewed if it's not in the item cache yet (which normy handles already). this is effectively an optimistic update so we don't need to refetch

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
