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
source: enriched
---

# fix(activity): deliver activity pushes without writing them to the device cache

[#10649](https://github.com/macro-inc/macro/pull/10649), merged 2026-11-13.

## Symptom

Bulk folder activity could drive repeated cache searches and entity-filter reads on an idle Home page.

## Root cause

The cache exchange wrote each activity subscription payload, advancing its revision and waking live reads even though no cache consumer used the payload.

## Fix

`normalized-cache-exchange.ts` adds an `isUncachedSubscription` option. `graphql-soup.ts` uses it to deliver activity pushes without cache writes while mounted activity queries can still refetch.

## How it was found

Sampling during a burst of activity pushes showed roughly twelve times as many searches and fifty times as many entity-filter reads.

## Prevention

`normalized-cache-exchange.test.ts`, `graphql-activity-updates.test.ts`, and `graphql-soup.test.ts` cover activity subscription delivery without cache writes.

## Prior art

None found.
