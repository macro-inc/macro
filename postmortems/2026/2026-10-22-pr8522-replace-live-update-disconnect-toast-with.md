---
pr: 8522
title: "fix(web): replace live-update disconnect toast with telemetry"
date: 2026-10-22
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
severity: user-facing
source: enriched
---

# fix(web): replace live-update disconnect toast with telemetry

[#8522](https://github.com/macro-inc/macro/pull/8522), merged 2026-10-22.

## Symptom

The app displayed a Live updates disconnected toast while GraphQL websocket recovery could still be underway.

## Root cause

The terminal subscription-result handler called `toast.failure` for the first error in each outage.

## Fix

In `graphql-soup-websocket.ts`, the lifecycle reports the outage through `Telemetry.error`. It still reports once per outage until the connected callback resets the guard.

## How it was found

_not recorded_

## Prevention

`graphql-soup-websocket.test.ts` asserts telemetry deduplication across outage and reconnection.

## Prior art

None found.
