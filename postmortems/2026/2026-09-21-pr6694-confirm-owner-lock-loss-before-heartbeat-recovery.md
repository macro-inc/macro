---
pr: 6694
title: "fix(cache): confirm owner lock loss before heartbeat recovery"
date: 2026-09-21
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-router.ts"
severity: user-facing
source: enriched
---

# fix(cache): confirm owner lock loss before heartbeat recovery

[#6694](https://github.com/macro-inc/macro/pull/6694), merged 2026-09-21.

## Symptom

A background tab could trigger persistent GraphQL cache recovery when its suspended worker missed a heartbeat.

## Root cause

The coordinator treated a heartbeat deadline as evidence the owner died even if the physical owner Web Lock was still held.

## Fix

Probe the Web Lock in `coordinator-router.ts` without waiting or stealing it. Retry the heartbeat if ownership remains or the probe fails, and use fenced recovery when the lock has been released.

## How it was found

_not recorded_

## Prevention

Add owner-lock heartbeat coverage in `coordinator-router.test.ts` and `browser-test/coordinator.browser.e2e.ts`.

## Prior art

 [#6173](https://github.com/macro-inc/macro/pull/6173): Earlier change to bound browser GraphQL cache recovery retries.
