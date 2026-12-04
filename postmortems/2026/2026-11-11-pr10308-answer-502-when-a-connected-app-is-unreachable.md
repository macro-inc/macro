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
source: enriched
---

# fix(agent-harness): answer 502 when a connected app is unreachable

[#10308](https://github.com/macro-inc/macro/pull/10308), merged 2026-11-11.

## Symptom

Listing or calling a connected app's tools returned a generic HTTP 500 when the remote app could not be reached.

## Root cause

The code-mode egress mapping treated upstream failures as a generic configuration error.

## Fix

In `connected_apps.rs`, upstream failures map to `ConnectedAppUnreachable`. The code-mode Axum router returns HTTP 502 and keeps diagnostic detail in server logs.

## How it was found

_not recorded_

## Prevention

`agent_code_mode/src/inbound/axum_router/test.rs` and `agent_harness_service/src/code_mode/connected_apps/test.rs` verify the status and egress mappings.

## Prior art

None found.
