---
pr: 12203
title: "fix(graphql-cache): leave a coordinator name that answers nobody"
date: 2026-11-26
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/checker/README.md"
  - "apps/web/src/lib/graphql-cache/checker/handover-plants.checker.test.ts"
  - "apps/web/src/lib/graphql-cache/checker/properties.ts"
  - "apps/web/src/lib/graphql-cache/checker/scenarios.ts"
  - "apps/web/src/lib/graphql-cache/checker/sim.ts"
  - "apps/web/src/lib/graphql-cache/checker/world.ts"
  - "apps/web/src/lib/graphql-cache/host/coordinator-generations.test.ts"
  - "apps/web/src/lib/graphql-cache/host/coordinator-generations.ts"
  - "apps/web/src/lib/graphql-cache/host/registration-retry.test.ts"
  - "apps/web/src/lib/graphql-cache/host/worker-host.ts"
  - "apps/web/src/lib/graphql-cache/telemetry.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/cache-lifecycle-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
  - "apps/web/src/lib/graphql-cache/worker/startup.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(graphql-cache): leave a coordinator name that answers nobody

[#12203](https://github.com/macro-inc/macro/pull/12203), merged 2026-11-26.

## Symptom

After a Firefox page process crashed, remaining pages could lose their shared cache and
wait up to 170 seconds before a write fell back to the network.

## Root cause

The SharedWorker name could stop answering, but recovery kept registering under that
same name instead of moving to a new one.

## Fix

`apps/web/src/lib/graphql-cache/host/` tracks coordinator generations and moves
registration to a newer name after repeated unanswered attempts. Worker and lock
coordination let other pages join the newer coordinator.

## How it was found

A Firefox crash loop reproduced the stuck coordinator after 20 of 276 process crashes.

## Prevention

`apps/web/src/lib/graphql-cache/host/coordinator-generations.test.ts` and
`registration-retry.test.ts` cover generation choice and retry.
`checker/handover-plants.checker.test.ts` and
`worker/browser-test/coordinator.browser.e2e.ts` cover recovery from lost or hung
coordinators.

## Prior art

- [#12023](https://github.com/macro-inc/macro/pull/12023): Also changes recovery for faults that previously disabled the cache until reload.
