---
pr: 13176
title: "fix(graphql-cache): stop reporting expected cache cancellations"
date: 2026-12-02
area: "graphql-cache"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/lib/core/util/fireAndForget.test.ts"
  - "apps/web/src/lib/core/util/fireAndForget.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/host/navigation-error.ts"
  - "apps/web/src/lib/queries/channel/directory-departures.test.ts"
  - "apps/web/src/lib/queries/channel/directory-departures.ts"
  - "apps/web/src/lib/queries/channel/directory-reconcile.test.ts"
  - "apps/web/src/lib/queries/channel/directory-reconcile.ts"
  - "apps/web/src/lib/queries/channel/directory.test.tsx"
  - "apps/web/src/lib/queries/channel/directory.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(graphql-cache): stop reporting expected cache cancellations

[#13176](https://github.com/macro-inc/macro/pull/13176), merged 2026-12-02.

## Symptom

Browser telemetry reported expected cache cancellations during navigation and sign-out as disposal errors.

## Root cause

Cache reporters did not consistently recognize navigation errors through uncertain-enqueue and GraphQL network wrappers.

## Fix

The cache adds `isCacheNavigationCancellation` and uses it across the exchange, detached work, and subscription paths. Subscriptions still report unexpected disposal for the active host.

## How it was found

Browser telemetry showed about 1,200 expected cancellations matching the alert over three days.

## Prevention

`normalized-cache-exchange.test.ts` covers expected navigation cancellation handling.

## Prior art

None found.
