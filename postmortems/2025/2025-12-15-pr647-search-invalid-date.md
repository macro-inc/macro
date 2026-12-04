---
pr: 647
title: "fix: search invalid date"
date: 2025-12-15
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/queries/search.ts"
severity: user-facing
source: backfilled
---

# fix: search invalid date

[#647](https://github.com/macro-inc/macro/pull/647), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

math.max for [] is -infinity which goes through the null coalesce

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
