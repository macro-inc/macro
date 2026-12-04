---
pr: 2177
title: "fix(ci): Max concurrent typegen"
date: 2026-03-25
area: "ci"
crates: []
paths:
  - "js/app/scripts/generate-api-schema.ts"
severity: ci
source: backfilled
---

# fix(ci): Max concurrent typegen

[#2177](https://github.com/macro-inc/macro/pull/2177), merged 2026-03-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Building too many services at once was causing CI to get stuck (I think). Going to try this to see if it fixes

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
