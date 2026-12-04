---
pr: 11203
title: "fix(anthropic-gateway): accept sonnet 5.5 on macro credits"
date: 2026-11-18
area: "anthropic-gateway"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/anthropic_gateway.rs"
  - "services/agent_harness_service/src/anthropic_gateway/test.rs"
severity: user-facing
source: backfilled
---

# fix(anthropic-gateway): accept sonnet 5.5 on macro credits

[#11203](https://github.com/macro-inc/macro/pull/11203), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Agent teammates use `claude-sonnet-5-5` for call judging, model switching, and people appraisal, but the Anthropic gateway rejects that model on Macro credits.

## Fix

- Allow Sonnet 5.5 through the shared session and brain gateway, recording usage under its existing `claude-sonnet-5-5` pricing row.
- Add a request regression covering forwarding and metering, update the rejection list, and document the supported teammate model.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
