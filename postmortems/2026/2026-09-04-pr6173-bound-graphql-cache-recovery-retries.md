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
source: backfilled
---

# fix(web): bound GraphQL cache recovery retries

[#6173](https://github.com/macro-inc/macro/pull/6173), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Create a bounded limit of retires to acquire WAL lock with exponential backoff. Fallback to no-op normalized cache with error toast

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
