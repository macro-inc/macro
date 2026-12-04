---
pr: 12125
title: "fix(macrodb): let the read replica autoscale storage like its primary"
date: 2026-11-26
area: "macrodb"
crates: []
paths:
  - "infra/stacks/macrodb/index.ts"
severity: internal
source: backfilled
---

# fix(macrodb): let the read replica autoscale storage like its primary

[#12125](https://github.com/macro-inc/macro/pull/12125), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

The prod read replica has no storage ceiling (`MaxAllocatedStorage` unset), so it never autoscales. RDS scales each instance's storage on its own: when the primary autoscales, its replicas keep their allocated size. Both instances are 5000 GiB today and fill at the same rate, so the replica runs out first while the primary grows.

## Fix

The replica takes the primary's `max_allocated_storage` (prod 10000 GiB, dev 100 GiB). Changing `MaxAllocatedStorage` needs no reboot and no downtime, and RDS applies it immediately whatever `applyImmediately` says. Allocated storage stays at 5000 GiB; RDS grows it once free space stays under 10% for five minutes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
