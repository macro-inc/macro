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
source: enriched
---

# fix(cache): preserve notifications and batch resume refreshes

[#8954](https://github.com/macro-inc/macro/pull/8954), merged 2026-10-28.

## Symptom

Hidden browser tabs could delay notification callbacks until visible again. Resuming could cause repeated cache-driven refreshes.

## Root cause

Notification callbacks waited behind parked cache writes, and individual queued commits each emitted broad cache-change hints.

## Fix

The normalized cache exchange dispatches live notifications before persistence and traces the later cache work. The worker coordinator coalesces broad hints across its backlog while preserving individual writes and replies.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/graphql-cache/worker/coordinator-cache-changes.test.ts` covers catch-up hints, and `apps/web/src/lib/graphql-cache/worker/browser-test/parking.browser.e2e.ts` covers parked writes.

## Prior art

None found.
