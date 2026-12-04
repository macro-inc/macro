---
pr: 6013
title: "fix(agent_harness): source egress URL from Doppler"
date: 2026-08-28
area: "agent_harness"
crates:
  - "agent_harness_service"
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/api.rs"
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
  - "services/agent_harness_service/src/config.rs"
severity: user-facing
source: backfilled
---

# fix(agent_harness): source egress URL from Doppler

[#6013](https://github.com/macro-inc/macro/pull/6013), merged 2026-08-28.

## Symptom

_not recorded_

## Root cause

`macro_config` treats `APP_SECRETS_JSON` as the authoritative configuration object. When it did not contain `EGRESS_BASE_URL`, it did not fall back to the process environment entry injected by Pulumi, so the service silently used `http://localhost:8102`. Cursor cloud agents then attempted Macro, Linear, and other proxied MCP discovery against their own localhost.

The Doppler configs now contain:
- dev: `https://agent-harness-egress-dev.macro.com`
- prd: `https://agent-harness-egress.macro.com`

The synced dev Secrets Manager value was verified and the dev ECS service was restarted successfully. Production was not restarted. Existing Cursor agents retain creation-time MCP configuration and need to be recreated.

The Datadog trace used to diagnose this also showed that `CursorClient::create_agent` recorded the full MCP server value, including its bearer. The span now records only the server count.

## Fix

- use Doppler `APP_SECRETS_JSON` as the single runtime source for `EGRESS_BASE_URL`
- remove the ineffective duplicate Pulumi process environment entry
- require the egress URL at startup instead of silently falling back to localhost
- stop Cursor agent-creation spans from recording MCP headers and session bearers

## How it was found

_not recorded_

## Prevention

- `cargo test -p cursor_cloud_agents`
- `cargo test -p agent_harness_service`
- `cargo fmt --check`
- `bun run check` in `infra`
- `bunx biome check stacks/agent-harness-service/agent_harness_service.ts`
- `git diff --check`
- dev ECS service returned to one healthy running task
- no new `agent-harness-service` error logs after restart

## Prior art

_not recorded_
