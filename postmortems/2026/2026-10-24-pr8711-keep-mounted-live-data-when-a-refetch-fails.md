---
pr: 8711
title: "fix(cache): keep mounted live data when a refetch fails"
date: 2026-10-24
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
severity: user-facing
source: enriched
---

# fix(cache): keep mounted live data when a refetch fails

[#8711](https://github.com/macro-inc/macro/pull/8711), merged 2026-10-24.

## Symptom

A failed notification refresh could send the app to its fatal error screen with an undefined `items` read.

## Root cause

A failed network result with partial null data was reconciled into the mounted Soup page, removing the live `soup` field its readers held.

## Fix

In `normalized-cache-exchange.ts`, preserve the mounted view on an errored live network response and surface the error with that data. Continue accepting later valid updates.

## How it was found

Development browser errors coincided with notification reconciliation failures while the storage service's database pool timed out.

## Prevention

Add failed-refetch live-view coverage in `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`.

## Prior art

None found.
