---
pr: 7704
title: "fix(agent): record provider time to first chunk on agent-session turns"
date: 2026-10-07
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/telemetry.rs"
  - "crates/agent/src/test/agent_loop/test_telemetry.rs"
severity: user-facing
source: enriched
---

# fix(agent): record provider time to first chunk on agent-session turns

[#7704](https://github.com/macro-inc/macro/pull/7704), merged 2026-10-07.

## Symptom

Agent-session traces omitted provider time to first chunk.

## Root cause

The runtime disabled GenAI enrichment, and `GenAiContext::record_request` returned before creating the call span or stamping the request time.

## Fix

Record the call start even when enrichment is disabled and report request-to-first-chunk timing on the call span. Propagate the first model call's timing and chunk kind to the run span, replacing the earlier driver-to-first-item timing.

## How it was found

_not recorded_

## Prevention

Add telemetry-off coverage and update run-span assertions in `crates/agent/src/test/agent_loop/test_telemetry.rs`.

## Prior art

None found.
