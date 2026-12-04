---
pr: 12132
title: "fix(graphql-cache): keep a page's cache through an unanswered read and a taken lock"
date: 2026-11-25
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
severity: user-facing
source: enriched
---

# fix(graphql-cache): keep a page's cache through an unanswered read and a taken lock

[#12132](https://github.com/macro-inc/macro/pull/12132), merged 2026-11-25.

## Symptom

A browser page could lose its local GraphQL cache after an unanswered read or retain a cache host that never replied.

## Root cause

Authority read timeouts skipped transport ping recovery, and the coordinator treated a lock held by any build as evidence the original engine was alive.

## Fix

Await the authority read's transport ping within its visible-page budget. Identify the lock holder by its engine client ID and preserve the database when another engine has acquired the lock.

## How it was found

A two-build browser fault run reproduced both cache recovery failures.

## Prevention

Add recovery cases in `worker-host.test.ts`, `coordinator-router.test.ts` and `cache-engine-runtime.test.ts`.

## Prior art

- [#6694](https://github.com/macro-inc/macro/pull/6694): Added lock ownership checks to cache heartbeat recovery.
