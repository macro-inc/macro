---
pr: 5900
title: "fix(agent): pin sandbox models to Anthropic and surface model-change failures"
date: 2026-08-25
area: "agent"
crates:
  - "agent_harness"
  - "agent_harness_service"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/AgentSessionContext.tsx"
  - "apps/web/src/features/block-agent/context/create-composer-controller.test.ts"
  - "apps/web/src/features/block-agent/context/create-composer-controller.ts"
  - "apps/web/src/features/block-agent/debug/replay/driver.ts"
  - "apps/web/src/features/block-agent/state/control-message.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.ts"
  - "crates/agent_harness/container/opencode.json"
  - "crates/agent_harness/src/outbound/daytona/client.rs"
  - "crates/agent_harness/src/outbound/daytona/manager.rs"
  - "crates/agent_harness/src/outbound/daytona/mod.rs"
  - "crates/agent_harness/src/outbound/daytona/types.rs"
  - "crates/agent_harness/src/outbound/local/manager.rs"
  - "crates/agent_harness/src/outbound/local/manager/test.rs"
  - "crates/agent_harness/src/outbound/namespace/manager.rs"
  - "crates/agent_harness/src/outbound/namespace/types.rs"
  - "services/agent_harness_service/src/config.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(agent): pin sandbox models to Anthropic and surface model-change failures

[#5900](https://github.com/macro-inc/macro/pull/5900), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Pins the sandbox's opencode to the anthropic provider, injects ANTHROPIC_API_KEY into sandboxes at creation, unsticks the composer when a model change is rejected, and treats Daytona 404s on stop/delete as success. Requires adding ANTHROPIC_API_KEY to the agent-harness-service Doppler configs and rebuilding the macro-agent-harness Daytona snapshot after merge.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/context/create-composer-controller.test.ts`

## Prior art

_not recorded_
