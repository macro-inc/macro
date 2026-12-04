---
pr: 1582
title: "fix: make channels immediately available for search with delayed queue util"
date: 2026-02-19
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/app/component/next-soup/search-context.tsx"
  - "js/app/packages/app/component/next-soup/search-utils.ts"
  - "js/app/packages/core/util/delayedQueue.test.ts"
  - "js/app/packages/core/util/delayedQueue.ts"
  - "js/app/packages/core/vitest.config.ts"
severity: user-facing
source: backfilled
---

# fix: make channels immediately available for search with delayed queue util

[#1582](https://github.com/macro-inc/macro/pull/1582), merged 2026-02-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

the throttled dependent signal was throttling after the first default empty array so the channels didn't become available until 5 seconds later. Adds a delayed queue util for this purpose

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/delayedQueue.test.ts`

## Prior art

_not recorded_
