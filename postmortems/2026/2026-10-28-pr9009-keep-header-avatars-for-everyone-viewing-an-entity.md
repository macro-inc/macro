---
pr: 9009
title: "fix(presence): keep header avatars for everyone viewing an entity"
date: 2026-10-28
area: "presence"
crates:
  - "agent_harness_service"
  - "connection_gateway"
  - "web"
paths:
  - "apps/web/src/lib/core/signal/tabFocus.ts"
  - "apps/web/src/lib/core/state/liveIndicators.test.ts"
  - "apps/web/src/lib/queries/messages/tests/subscription.test.ts"
  - "apps/web/src/lib/service-clients/service-connection/client.ts"
  - "services/agent_harness_service/src/cognition/api/context/test.rs"
  - "services/connection_gateway/AGENTS.md"
  - "services/connection_gateway/src/model/connection.rs"
  - "services/connection_gateway/src/model/connection/tests.rs"
  - "services/connection_gateway/src/service/connection.rs"
  - "services/connection_gateway/src/service/connection/test.rs"
  - "services/connection_gateway/src/service/dynamodb.rs"
  - "services/connection_gateway/src/service/tracker.rs"
severity: user-facing
source: enriched
---

# fix(presence): keep header avatars for everyone viewing an entity

[#9009](https://github.com/macro-inc/macro/pull/9009), merged 2026-10-28.

## Symptom

Header presence could omit active viewers, including a viewer reading in a visible but unfocused window.

## Root cause

The browser heartbeat required focus. The gateway could wrap a timestamp subtraction under clock skew and could not recover when a ping found a missing row.

## Fix

`service-connection/client.ts` uses tab visibility for heartbeats. The gateway handles clock skew in its activity check and recreates a missing presence row on ping.

## How it was found

A week of telemetry recorded 3,636 heartbeat lapses from visible but unfocused tabs. The presence pipeline was traced from subscription to header avatars.

## Prevention

`apps/web/src/lib/core/state/liveIndicators.test.ts` and `apps/web/src/lib/queries/messages/tests/subscription.test.ts` update client coverage. Gateway tests cover activity age and restoration on ping.

## Prior art

- [#7231](https://github.com/macro-inc/macro/pull/7231): Added the presence telemetry used to trace missing viewers.
