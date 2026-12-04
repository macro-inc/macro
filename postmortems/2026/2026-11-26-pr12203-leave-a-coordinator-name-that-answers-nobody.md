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
source: backfilled
---

# fix(graphql-cache): leave a coordinator name that answers nobody

[#12203](https://github.com/macro-inc/macro/pull/12203), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

A page reaches the cache through a coordinator, a SharedWorker found by its name. In Firefox, when the process of the page that started that worker crashes, the name can be left answering nobody until every page of the build is closed. The remaining pages keep asking under that name. Their cache is gone, and a write that the user makes meanwhile takes up to 170 s to fall through to the network.

Crash loop against a production build of `main`, three pages, the one that started the coordinator crashes (Firefox): 20 of 276 crashes end this way. A hung coordinator, in any browser, leaves pages in the same place.

## Fix

The name of a coordinator gets a generation. Generation 0 is the name as it was.

```
 page                                             coordinator
 ────                                             ───────────
 pick: newest generation whose lock is held       lock graphql-cache-coordinator:
       else the last one used                          {scope}:{buildTime}:{generation}:{uuid}
   │                                                 │
 register ── answered ──────────────────────────▶ serve
   │
   └─ unanswered, again and again
        ├─ a newer generation runs ───▶ go there
        ├─ attempts are left ─────────▶ same name, again
        └─ none left: take the turn lock, look once more,
           mint max(now, generation + 1) ─────────▶ starts; ends itself if a higher one runs,
                                                    steals the lock of every lower one
                                                       │
                                  lower one, hung or not: drains its engine, tells its
                                  pages `connection-closed`, gives up the owner lock
```

- **Agreed.** The lock list is the only register. Pages of one build take turns to mint; a page that waits looks at the list every second and joins a newer coordinator without using up an attempt. Several pages that find the name dead at once end up on one generation.
- **Guarded.** Nothing about who may open the database changes: the new coordinator's engine waits for the owner lock as a newly opened build does, so two engines never have the files open together.
- **Cautious.** A page that cannot read the list of locks (an error, or no answer in 5 s) never mints. Only exclusively held locks count as a running coordinator.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/checker/handover-plants.checker.test.ts`
- `apps/web/src/lib/graphql-cache/host/coordinator-generations.test.ts`
- `apps/web/src/lib/graphql-cache/host/registration-retry.test.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/cache-lifecycle-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/cache-coordinator-runtime.test.ts`
- `apps/web/src/lib/graphql-cache/worker/cache-engine-runtime.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts`

## Prior art

_not recorded_
