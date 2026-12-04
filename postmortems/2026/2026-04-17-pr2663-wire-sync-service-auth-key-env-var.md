---
pr: 2663
title: "fix(agent-schedule-service): wire SYNC_SERVICE_AUTH_KEY env var"
date: 2026-04-17
area: "agent-schedule-service"
crates: []
paths:
  - "infra/stacks/agent-schedule-service/Pulumi.dev.yaml"
  - "infra/stacks/agent-schedule-service/Pulumi.prod.yaml"
  - "infra/stacks/agent-schedule-service/index.ts"
severity: internal
source: backfilled
---

# fix(agent-schedule-service): wire SYNC_SERVICE_AUTH_KEY env var

[#2663](https://github.com/macro-inc/macro/pull/2663), merged 2026-04-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The agent-schedule-service container was crashing on startup with `An error occurred while reading envvar: SYNC_SERVICE_AUTH_KEY. Err: environment variable not found` because `ai_tools::build_tool_service_context_from_env` requires it but the infra stack never set it.
- Wire `SYNC_SERVICE_AUTH_KEY` (secret name) into the task's env vars, add its ARN to `secretKeyArns` so the task role can fetch the value at runtime, and map `sync_service_auth_key` to `sync-service-key-{dev,prod}` in the Pulumi configs, matching how `document-cognition-service`, `cloud-storage-service`, `mcp-server`, and `search-processing-service` already handle it.
- Audited every env var read by `scheduled_action/src/bins/service.rs` and `build_tool_service_context_from_env`; this was the only missing one.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
