---
pr: 2402
title: "fix(ci): runner race condition"
date: 2026-04-06
area: "ci"
crates: []
paths:
  - ".github/workflows/reusable-deploy-service.yml"
severity: ci
source: backfilled
---

# fix(ci): runner race condition

[#2402](https://github.com/macro-inc/macro/pull/2402), merged 2026-04-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We had an unintended race condition when spinning up a bunch of runners to deploy services due to using the same run_id which does not change for each job in a matrix. This will resolve the weird case where some services would never have a runner pick up their job.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
