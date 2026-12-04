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
source: enriched
---

# fix: make channels immediately available for search with delayed queue util

[#1582](https://github.com/macro-inc/macro/pull/1582), merged 2026-02-19.

## Symptom

Channels were absent from search for about five seconds after the query data became available.

## Root cause

In `next-soup/search-context.tsx`, the throttled signal treated the initial empty array as its first emission and throttled the first real result.

## Fix

The search context uses `delayedQueue` from `core/util/delayedQueue.ts`. The queue waits for activation, publishes the first qualifying value immediately, and spaces later updates by the interval.

## How it was found

_not recorded_

## Prevention

`core/util/delayedQueue.test.ts` checks the pre-activation null state, immediate first delivery, and pacing of subsequent values.

## Prior art

None found.
