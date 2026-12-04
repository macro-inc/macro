---
pr: 4117
title: "fix(ci): auto deploy lexical service on path changes"
date: 2026-06-16
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-lexical-service.yml"
severity: ci
source: backfilled
---

# fix(ci): auto deploy lexical service on path changes

[#4117](https://github.com/macro-inc/macro/pull/4117), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- run lexical-service deploy automatically on pushes to `main` when lexical service/core-related paths change
- deploy both `dev` and `prod` automatically using a matrix
- keep manual dispatch for one selected environment

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
