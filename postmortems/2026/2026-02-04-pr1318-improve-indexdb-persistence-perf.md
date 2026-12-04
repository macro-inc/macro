---
pr: 1318
title: "fix(persistence): improve indexdb persistence perf"
date: 2026-02-04
area: "persistence"
crates: []
paths:
  - "js/app/packages/queries/storage/idb.ts"
severity: user-facing
source: backfilled
---

# fix(persistence): improve indexdb persistence perf

[#1318](https://github.com/macro-inc/macro/pull/1318), merged 2026-02-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- cache idb connections
- debounce persistence flushes
- no stringify

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
