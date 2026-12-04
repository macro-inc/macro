---
pr: 8954
title: "fix(cache): preserve notifications and batch resume refreshes"
date: 2026-10-28
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-cache-testing.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/exchange/subscription-cache-trace.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/parking-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-change-batch.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-cache-changes.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-notification-receipt.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-notification-receipt.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(cache): preserve notifications and batch resume refreshes

[#8954](https://github.com/macro-inc/macro/pull/8954), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Parking browser storage blocked notification callbacks until a tab became visible.
On return, individual queued commits also triggered repeated refreshes of
cache-driven views.

## Fix

- Deliver live notification callbacks before persistence, with linked receipt,
  queue-wait, and cache-application tracing. Mark listener failures without
  interrupting other listeners or replaying alerts.
- Coalesce broad cache-change hints across the coordinator backlog while preserving
  individual commits, replies, reset fences, dependency updates, and mutation
  settlements.
- Cover client exchange ordering, parked notification delivery, trace linkage,
  and catch-up batches; update notification and cache lifecycle guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/browser-test/parking-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-cache-changes.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-notification-receipt.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
