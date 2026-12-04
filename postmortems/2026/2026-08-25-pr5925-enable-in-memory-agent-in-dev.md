---
pr: 5925
title: "fix(agent-harness): enable in-memory agent in dev"
date: 2026-08-25
area: "agent-harness"
crates:
  - "agent_harness_service"
paths:
  - "infra/packages/shared/src/ai_tools.ts"
  - "infra/stacks/agent-harness-service/agent_harness_service.ts"
  - "infra/stacks/agent-harness-service/index.ts"
  - "services/agent_harness_service/src/config.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): enable in-memory agent in dev

[#5925](https://github.com/macro-inc/macro/pull/5925), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

The development harness was missing AI-tool permissions and configuration needed for the in-memory runtime.

## Fix

Include its service role in the development AI-tool roles in `infra/packages/shared/src/ai_tools.ts`. Configure its tool queues, bucket access and development settings in the agent harness stack.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
