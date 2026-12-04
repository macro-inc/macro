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
source: enriched
---

# fix(agent_harness): source egress URL from Doppler

[#6013](https://github.com/macro-inc/macro/pull/6013), merged 2026-08-28.

## Symptom

Cloud agent sessions tried to discover proxied MCP tools on localhost.

## Root cause

The agent harness read `EGRESS_BASE_URL` from `APP_SECRETS_JSON`, where it was absent. The separate Pulumi environment variable did not populate that config and the service used its localhost default.

## Fix

Require the egress URL in `services/agent_harness_service/src/config.rs` and remove the duplicate Pulumi environment injection. Configure the URL through the runtime secrets object and limit agent creation span fields in `cursor_cloud_agents/src/api.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
