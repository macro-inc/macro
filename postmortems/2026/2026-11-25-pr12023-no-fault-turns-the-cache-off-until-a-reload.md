---
pr: 12023
title: "fix(graphql-cache): no fault turns the cache off until a reload"
date: 2026-11-25
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-cache-testing.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/projected-list.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.test.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.ts"
  - "apps/web/src/lib/graphql-cache/checker/README.md"
  - "apps/web/src/lib/graphql-cache/checker/explore.ts"
  - "apps/web/src/lib/graphql-cache/checker/fake-engine.ts"
  - "apps/web/src/lib/graphql-cache/checker/handover-plants.checker.test.ts"
  - "apps/web/src/lib/graphql-cache/checker/handover.checker.test.ts"
  - "apps/web/src/lib/graphql-cache/checker/known-violations.ts"
  - "apps/web/src/lib/graphql-cache/checker/properties.ts"
  - "apps/web/src/lib/graphql-cache/checker/scenarios.ts"
  - "apps/web/src/lib/graphql-cache/checker/sim.ts"
  - "apps/web/src/lib/graphql-cache/checker/world.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-telemetry.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/graphql-cache/host/errors.ts"
  - "apps/web/src/lib/graphql-cache/host/read-availability.test.ts"
  - "apps/web/src/lib/graphql-cache/host/read-availability.ts"
  - "apps/web/src/lib/graphql-cache/host/registration-retry.test.ts"
  - "apps/web/src/lib/graphql-cache/host/retirable-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/retirable-host.ts"
  - "apps/web/src/lib/graphql-cache/host/types.ts"
  - "apps/web/src/lib/graphql-cache/host/visible-timeout.test.ts"
  - "apps/web/src/lib/graphql-cache/host/visible-timeout.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration-helpers.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/lifecycle.test.ts"
  - "apps/web/src/lib/graphql-cache/lifecycle.ts"
  - "apps/web/src/lib/graphql-cache/protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/scope.test.ts"
  - "apps/web/src/lib/graphql-cache/scope.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-otel.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-relay.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry-relay.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.test.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/bench-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/cache-lifecycle-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/cache-recovery-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-cache-changes.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-core.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-handoff.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-handoff.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-parking.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-takeover.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-visibility.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/effect-worker-transport.ts"
  - "apps/web/src/lib/graphql-cache/worker/startup.ts"
  - "apps/web/src/lib/graphql-cache/worker/visible-time.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/visible-time.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/use-calendar-cache.test.ts"
  - "apps/web/src/lib/queries/calendar/graphql/use-calendar-cache.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-error-throttle.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-error-throttle.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/cache-recovery.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-authority.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-access-cache.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(graphql-cache): no fault turns the cache off until a reload

[#12023](https://github.com/macro-inc/macro/pull/12023), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

The local cache has one engine per profile, in one tab, and hands it from tab to tab. Faults around a handover could wipe the database with every write still queued in it, leave every open tab without its cache until it was reloaded, or make a wait last forever. When that happened, nothing said why.

This lands five reviewed pull requests together: #11987, #12003, #12014, #12019 and the work that was already here. They build on each other and were reviewed as one stack. The diff against main is exactly the sum of the five, 88 files.

## Fix

While no engine can open the database the coordinator goes on trying at a capped rate (at once, then 100 ms doubling to 30 s). The handshake with a later engine ends the pause. `getGraphqlSoupCacheHost()` changes at both ends, reactively.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/context/quickAccess/projected-list.test.ts`
- `apps/web/src/lib/core/util/reloadForNewerBuild.test.ts`
- `apps/web/src/lib/graphql-cache/checker/handover-plants.checker.test.ts`
- `apps/web/src/lib/graphql-cache/checker/handover.checker.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/mutation-queue-owner.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts`
- `apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts`
- `apps/web/src/lib/graphql-cache/host/read-availability.test.ts`
- `apps/web/src/lib/graphql-cache/host/registration-retry.test.ts`
- `apps/web/src/lib/graphql-cache/host/retirable-host.test.ts`
- `apps/web/src/lib/graphql-cache/host/visible-timeout.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.integration.test.ts`
- `apps/web/src/lib/graphql-cache/host/worker-host.test.ts`
- `apps/web/src/lib/graphql-cache/lifecycle.test.ts`
- `apps/web/src/lib/graphql-cache/protocol.test.ts`
- `apps/web/src/lib/graphql-cache/scope.test.ts`
- `apps/web/src/lib/graphql-cache/telemetry-otel.test.ts`
- `apps/web/src/lib/graphql-cache/telemetry-relay.test.ts`
- `apps/web/src/lib/graphql-cache/telemetry.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/bench-harness.ts`

## Prior art

_not recorded_
