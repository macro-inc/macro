---
pr: 42
title: "fix(ci): use bunx vitest, and upgrade bun to 1.3.0"
date: 2025-11-11
area: "ci"
crates: []
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "js/app/bun.lock"
  - "js/app/package.json"
severity: ci
source: backfilled
---

# fix(ci): use bunx vitest, and upgrade bun to 1.3.0

[#42](https://github.com/macro-inc/macro/pull/42), merged 2025-11-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Something is wrong with the bun module resolution in 1.3.2, have to run tests using bunx instead of through bun package.json

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
