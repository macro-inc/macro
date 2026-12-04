---
pr: 10308
title: "fix(agent-harness): answer 502 when a connected app is unreachable"
date: 2026-11-11
area: "agent-harness"
crates:
  - "agent_code_mode"
  - "agent_harness_service"
paths:
  - "crates/agent_code_mode/src/domain/models.rs"
  - "crates/agent_code_mode/src/inbound/axum_router.rs"
  - "crates/agent_code_mode/src/inbound/axum_router/test.rs"
  - "services/agent_harness_service/src/code_mode/connected_apps.rs"
  - "services/agent_harness_service/src/code_mode/connected_apps/test.rs"
severity: user-facing
source: backfilled
---

# fix(agent-harness): answer 502 when a connected app is unreachable

[#10308](https://github.com/macro-inc/macro/pull/10308), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Listing or calling a connected MCP app's tools returned a generic 500 ("could not read code execution") whenever the app's server could not be reached or dropped the connection. That is an upstream failure, not a fault in Macro, and the 500 gave the agent nothing it could act on or retry. These were the largest block of 500s on the connected-apps tools route.

## Fix

- Add `CodeModeError::ConnectedAppUnreachable`, answered as 502 with a stable message that does not leak upstream detail.
- Map egress upstream failures to it instead of the "code execution is not configured" catch-all. Upstream detail stays in the server warn log.
- Unit tests for the status mapping and for the egress error mapping.

The OpenAPI specs are unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
