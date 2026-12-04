---
pr: 1087
title: "fix: channel name in search should appear regardless of order"
date: 2026-01-20
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/freshSort.test.ts"
  - "js/app/packages/core/util/freshSort.ts"
  - "js/app/packages/core/util/fuzzy.test.ts"
  - "js/app/packages/core/util/fuzzy.ts"
severity: user-facing
source: backfilled
---

# fix: channel name in search should appear regardless of order

[#1087](https://github.com/macro-inc/macro/pull/1087), merged 2026-01-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- support comma OR space delimited local fuzzy match+highlight
- use this for local search in unified list view

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/freshSort.test.ts`
- `js/app/packages/core/util/fuzzy.test.ts`

## Prior art

_not recorded_
