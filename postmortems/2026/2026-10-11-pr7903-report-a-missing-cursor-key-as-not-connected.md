---
pr: 7903
title: "fix(agent-harness): report a missing Cursor key as not connected instead of 502"
date: 2026-10-11
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/agent_harness/src/domain/capability_discovery.rs"
  - "crates/agent_harness/src/domain/model_load.rs"
  - "crates/agent_harness/src/inbound/capability_discovery.rs"
  - "crates/agent_harness/src/inbound/model_load.rs"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "services/agent_harness_service/src/model_providers/cursor.rs"
  - "services/agent_harness_service/src/model_providers/cursor/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): report a missing Cursor key as not connected instead of 502

[#7903](https://github.com/macro-inc/macro/pull/7903), merged 2026-10-11.

## Symptom

Capability and model discovery could return HTTP 502 for a user who had never connected Cursor.

## Root cause

The Cursor probes wrapped `HarnessError::CursorNotConnected` as generic probe failure, which the handlers translated to Bad Gateway.

## Fix

Map the missing-key error to the disconnected outcome in `model_providers/cursor.rs`. Document HTTP 409 for a disconnected Cursor account in the two inbound handlers.

## How it was found

Production traces showed almost all failed discovery requests finishing too quickly to be upstream failures.

## Prevention

`services/agent_harness_service/src/model_providers/cursor/test.rs` covers the disconnected outcome for a missing key.

## Prior art

None found.
