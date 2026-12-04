---
pr: 7952
title: "fix(cache): don't report cancelled query reads as cache errors"
date: 2026-10-13
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/exchange/document-query-reader.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/document-query-reader.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
severity: user-facing
source: enriched
---

# fix(cache): don't report cancelled query reads as cache errors

[#7952](https://github.com/macro-inc/macro/pull/7952), merged 2026-10-13.

## Symptom

Ordinary GraphQL cache cancellations produced console and telemetry errors saying the query read was invalidated.

## Root cause

Teardown or cache clearing dropped the read cursor. The normalized cache exchange reported the resulting throw before checking whether the read was still current.

## Fix

Give invalidated reads their own `QueryReadInvalidatedError` in `document-query-reader.ts` and suppress it in `normalized-cache-exchange.ts` when the operation has been canceled.

## How it was found

The PR body records the console message and about 1,000 matching telemetry events per day.

## Prevention

`document-query-reader.test.ts` and `normalized-cache-exchange.test.ts` exercise invalidation and cancellation without error reporting.

## Prior art

- [#7512](https://github.com/macro-inc/macro/pull/7512): introduced the read path associated with the new cancellation telemetry.
