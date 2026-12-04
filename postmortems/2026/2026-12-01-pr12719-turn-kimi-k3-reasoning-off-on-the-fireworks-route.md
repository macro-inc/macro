---
pr: 12719
title: "fix(agent-harness): turn Kimi K3 reasoning off on the Fireworks route"
date: 2026-12-01
area: "agent-harness"
crates:
  - "agent_harness_service"
paths:
  - "docs/design/agent-teammates-captcha.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/fireworks_gateway.rs"
  - "services/agent_harness_service/src/fireworks_gateway/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): turn Kimi K3 reasoning off on the Fireworks route

[#12719](https://github.com/macro-inc/macro/pull/12719), merged 2026-12-01.

## Symptom

Gateway model calls spent tens of seconds waiting on the provider before producing a response.

## Root cause

`fireworks_gateway.rs` let the routed model use the provider's default reasoning setting even for a narrow tool-selection task.

## Fix

`pinned_request` sets reasoning effort to none for the fixed model route. The pinned gateway behavior applies to streaming and non-streaming calls.

## How it was found

Gateway traces showed about 55 seconds of provider wait per call, and direct comparison requests isolated the reasoning setting.

## Prevention

`services/agent_harness_service/src/fireworks_gateway/test.rs` checks the reasoning field on forwarded completions and streams.

## Prior art

None found.
