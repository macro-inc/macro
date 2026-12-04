---
pr: 511
title: "fix?(soup): remove reconcile from entity queries"
date: 2025-12-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/Provider.tsx"
severity: user-facing
source: backfilled
---

# fix?(soup): remove reconcile from entity queries

[#511](https://github.com/macro-inc/macro/pull/511), merged 2025-12-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Every entity query would need to perform an O(n^2) reconcile step for every fetch, which I believe was causing performance issues when switching tabs.



- This query client will be consolidated anyway soon.
- Seems like this reconcile was here to try and ensure referencial stability, but don't think it is needed.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
