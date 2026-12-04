---
pr: 6173
title: "fix(web): bound GraphQL cache recovery retries"
date: 2026-09-04
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(web): bound GraphQL cache recovery retries

[#6173](https://github.com/macro-inc/macro/pull/6173), merged 2026-09-04.

## Symptom

The GraphQL cache could remain stuck recovering when it could not acquire the write-ahead log lock.

## Root cause

The coordinator recovery protocol kept retrying without a terminal failure state.

## Fix

Bound the lock recovery attempts and use exponential backoff. Propagate terminal failure through the worker protocol and have `graphql-soup.ts` show an error and fall back to a no-op cache.

## How it was found

_not recorded_

## Prevention

Add recovery failure coverage in the GraphQL cache coordinator core, protocol, router, and page-adapter tests, and fallback coverage in `graphql-soup.test.ts`.

## Prior art

None found.
