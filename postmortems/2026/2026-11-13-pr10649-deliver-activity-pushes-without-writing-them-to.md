---
pr: 10649
title: "fix(activity): deliver activity pushes without writing them to the device cache"
date: 2026-11-13
area: "activity"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-activity-updates.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-activity-updates.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(activity): deliver activity pushes without writing them to the device cache

[#10649](https://github.com/macro-inc/macro/pull/10649), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A bulk upload or delete sends one activity push per item to everyone with access to the folder, and the cache exchange wrote each push into the device cache. Every write advances the cache revision, so open lists and broadly registered live queries read again: with pushes arriving about 31 times a second, an idle Home page ran roughly twelve times as many cache searches and fifty times as many entity-filter reads as when quiet. No reader takes pushed events from the cache (a push only tells mounted activity queries to refetch), so the exchange gains an `isUncachedSubscription` option and the activity subscription is now delivered without a cache write.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-activity-updates.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
