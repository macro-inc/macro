---
pr: 6694
title: "fix(cache): confirm owner lock loss before heartbeat recovery"
date: 2026-09-21
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
severity: user-facing
source: backfilled
---

# fix(cache): confirm owner lock loss before heartbeat recovery

[#6694](https://github.com/macro-inc/macro/pull/6694), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes an issue where a suspended worker due to inactive tab would trigger the watchdog heartbeat timeout

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts`

## Prior art

_not recorded_
