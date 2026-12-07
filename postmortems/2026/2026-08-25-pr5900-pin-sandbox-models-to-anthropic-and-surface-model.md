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
source: enriched
---

# fix(agent): pin sandbox models to Anthropic and surface model-change failures

[#5900](https://github.com/macro-inc/macro/pull/5900), merged 2026-08-25.

## Symptom

A rejected agent model change could leave the composer waiting indefinitely.

## Root cause

`createComposerController` waited for the session model to change, but rejection only appeared in the control outcome associated with the request ID.

## Fix

`AgentSessionContext.tsx` passes control outcomes to the controller so a rejection resolves the pending state. The sandbox provisioning path also pins its model provider, supplies its API credential, and treats stop or delete responses of 404 as success.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/context/create-composer-controller.test.ts` adds rejected-model-change coverage. `crates/agent_harness/src/outbound/local/manager/test.rs` updates local manager coverage.

## Prior art

None found.
