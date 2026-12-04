---
pr: 1011
title: "fix(ci): do not run gen-api unless rust files have changed"
date: 2026-01-15
area: "ci"
crates: []
paths:
  - ".github/workflows/web-app-check-main.yml"
severity: ci
source: backfilled
---

# fix(ci): do not run gen-api unless rust files have changed

[#1011](https://github.com/macro-inc/macro/pull/1011), merged 2026-01-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We currently run gen-api for every web-app PR even though this only changes if you are updating rust/cloud-storage files. This will save ~ 10 minutes per run as that is how long generating api types takes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
