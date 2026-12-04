---
pr: 5344
title: "fix(core): stop ParamsProvider triggering reactivity on all url params changes"
date: 2026-07-31
area: "core"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/ParamsProvider.test.tsx"
  - "apps/web/src/lib/core/component/ParamsProvider.tsx"
severity: user-facing
source: backfilled
---

# fix(core): stop ParamsProvider triggering reactivity on all url params changes

[#5344](https://github.com/macro-inc/macro/pull/5344), merged 2026-07-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes ParamsProvider to expose per-param accessors instead of one shallow-merged object, preventing *ALL* url param changes from retriggering downstream effects.

Also adds a scoped navigation value bumping for goToLocationFromParams, so imperative navigation still reruns consumers for explicitly targeted params even when the value is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/ParamsProvider.test.tsx`

## Prior art

_not recorded_
