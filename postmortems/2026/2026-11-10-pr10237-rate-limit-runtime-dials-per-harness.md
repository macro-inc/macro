---
pr: 10237
title: "fix(agent-harness): rate-limit runtime dials per harness"
date: 2026-11-10
area: "agent-harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/inbound/runtime_gateway.rs"
  - "crates/agent_harness/src/inbound/runtime_gateway/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): rate-limit runtime dials per harness

[#10237](https://github.com/macro-inc/macro/pull/10237), merged 2026-11-10.

## Symptom

Repeated runtime reconnects could starve an agent harness replica.

## Root cause

Each runtime websocket dial initiated another handshake, session listing, and reattach without admission limits.

## Fix

The runtime gateway applies a bounded per-harness dial budget before upgrade. Requests over budget receive HTTP 429 and a retry delay, and the gateway records the dial outcome.

## How it was found

_not recorded_

## Prevention

`agent_harness/src/inbound/runtime_gateway/test.rs` adds dial budget and refusal coverage.

## Prior art

- [#9225](https://github.com/macro-inc/macro/pull/9225): Added native session reattach work after runtime reconnects.
