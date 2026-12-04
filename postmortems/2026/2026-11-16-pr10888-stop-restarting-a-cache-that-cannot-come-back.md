---
pr: 10888
title: "fix(graphql-cache): stop restarting a cache that cannot come back"
date: 2026-11-16
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/worker-core.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: enriched
---

# fix(graphql-cache): stop restarting a cache that cannot come back

[#10888](https://github.com/macro-inc/macro/pull/10888), merged 2026-11-16.

## Symptom

Some tabs restarted the local GraphQL cache more than a hundred times in one page session.

## Root cause

The coordinator reported permanent supersession using the retryable owner-lock error. Repeated failures after initially successful recovery also lacked a cumulative limit.

## Fix

`protocol.ts` and `worker-host.ts` distinguish `cache-superseded` from transient handoff failures. The cache recovery flow stops after ten consecutive relapses.

## How it was found

Production telemetry counted 465 recoveries across 57 page loads in seven days.

## Prevention

`worker-host.test.ts`, the coordinator tests, and `service-storage/cache-recovery.test.ts` cover supersession and capped recovery.

## Prior art

- [#9161](https://github.com/macro-inc/macro/pull/9161): Earlier database ownership handoff work.
