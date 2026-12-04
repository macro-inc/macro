---
pr: 413
title: "fix(iac): queue alarm description"
date: 2025-12-02
area: "iac"
crates: []
paths:
  - "infra/packages/resources/src/resources/queue_alarms.ts"
severity: internal
source: backfilled
---

# fix(iac): queue alarm description

[#413](https://github.com/macro-inc/macro/pull/413), merged 2025-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Updates the description for the alarms to use `pulumi.interpolate` so we get the correct queue name in the description.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
