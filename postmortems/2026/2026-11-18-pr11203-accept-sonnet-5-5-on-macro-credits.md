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
source: enriched
---

# fix(anthropic-gateway): accept sonnet 5.5 on macro credits

[#11203](https://github.com/macro-inc/macro/pull/11203), merged 2026-11-18.

## Symptom

Agent teammates using Macro credits received a gateway rejection for Sonnet 5.5.

## Root cause

The shared Anthropic gateway's model allowlist omitted `claude-sonnet-5-5`.

## Fix

In `agent_harness_service/src/anthropic_gateway.rs`, the gateway accepts `Sonnet55` and records usage against the existing pricing ID. The supported-model error list includes it.

## How it was found

_not recorded_

## Prevention

`anthropic_gateway/test.rs` checks forwarding and metering.

## Prior art

None found.
