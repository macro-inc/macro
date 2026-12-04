---
pr: 6255
title: "fix: new app views feature flag ready wait causing infinite loading"
date: 2026-09-08
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
severity: user-facing
source: backfilled
---

# fix: new app views feature flag ready wait causing infinite loading

[#6255](https://github.com/macro-inc/macro/pull/6255), merged 2026-09-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds a timeout for the ready state and falls back to the legacy views

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
