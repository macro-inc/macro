---
pr: 11971
title: "fix(graphql-cache): retry the cache after a coordinator restart"
date: 2026-11-24
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): retry the cache after a coordinator restart

[#11971](https://github.com/macro-inc/macro/pull/11971), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

When the cache's coordinator SharedWorker restarts under a page, the page treated the result as damaged storage. Page recovery (`cache-recovery.ts`) does not retry an untyped error, so the cache stayed off for the rest of the page session: the email composer showed "Saved on this device; waiting to sync… Update or reload Macro to recover local storage", and draft autosaves stayed queued until a reload. Safari can reconnect a port to a fresh worker global, so it hits this most.

In the 7 days before this change, production web telemetry had 135 tabs whose cache initialization failed with "cache coordinator transport restarted", 124 `graphql.cache_recovery_stopped` events with `cache.error_code=transport`, and 1 registration that failed with the transport's own "Effect worker transport restarted".

A coordinator restart leaves storage alone: the host already preserves the database and its scope on that path, and never replays an uncertain enqueue. So it is safe to retry.

## Fix

```
coordinator restarts (second ready frame on the port)
  ├─ in-place reconnect: pending requests, startup included, reject  ─┐
  ├─ restarts use up COORDINATOR_CONNECT_ATTEMPTS                     ├─> CoordinatorRestartedError
  └─ every registration attempt meets a restarted coordinator        ─┘   (owner-epoch-lost, database and scope kept)
                                                                                 │
page recovery: canRetryCacheFailure → true → 'unavailable' → backoff → rebuild host
```

Before, the three paths produced a plain `CacheResponseError` or the transport's `WorkerRestartedError`, so recovery went to `recovery-required` and stopped.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts`
- `apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
