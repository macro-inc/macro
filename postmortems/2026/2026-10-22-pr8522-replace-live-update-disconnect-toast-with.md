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
source: backfilled
---

# fix(web): replace live-update disconnect toast with telemetry

[#8522](https://github.com/macro-inc/macro/pull/8522), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Fresh app downloads show a **Live updates disconnected** toast. Users cannot usefully act on it, and it fires even when the GraphQL websocket is still retrying. Wolf asked that this toast never appear, and that the same moment report through Telemetry instead.

## Fix

`createGraphqlSoupSubscriptionsLifecycle` still treats a subscription `result.error` as a terminal outage (once, until `connected()` resets the flag). It no longer calls `toast.failure`. It reports `Telemetry.error` with `error.source: graphql-soup-websocket` so Datadog still sees the disconnect.

Reconnect on foreground/online is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`

## Prior art

_not recorded_
