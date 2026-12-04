---
pr: 1120
title: "fix: handle exact match scoring for command k fuzzy library"
date: 2026-01-21
area: "repo"
crates: []
paths:
  - "js/app/packages/core/util/freshSort.test.ts"
  - "js/app/packages/core/util/freshSort.ts"
severity: user-facing
source: backfilled
---

# fix: handle exact match scoring for command k fuzzy library

[#1120](https://github.com/macro-inc/macro/pull/1120), merged 2026-01-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

exact scoring was Infinity which would prevent boosts from working. now we clamp at a Finite number. Also adds tests/validation logic

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/freshSort.test.ts`

## Prior art

_not recorded_
