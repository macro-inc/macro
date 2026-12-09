---
pr: 7646
title: "fix(agent): keep the Anthropic prompt cache across LoadTools and sessions"
date: 2026-10-06
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
  - "ai_projections"
  - "src"
paths:
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/lib.rs"
  - "crates/agent/src/model/anthropic.rs"
  - "crates/agent/src/model/anthropic/test.rs"
  - "crates/agent/src/model/anthropic_prompt_layout.rs"
  - "crates/agent/src/model/anthropic_prompt_layout/test.rs"
  - "crates/agent/src/model/metering_http/test.rs"
  - "crates/agent/src/model/mod.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/agent_loop/mod.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent/src/test/test_hook.rs"
  - "crates/agent/src/test/test_router.rs"
  - "crates/agent/src/tool_adapter.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/ai_projections/src/outbound/agent_generator.rs"
severity: user-facing
source: enriched
---

# fix(agent): keep the Anthropic prompt cache across LoadTools and sessions

[#7646](https://github.com/macro-inc/macro/pull/7646), merged 2026-10-06.

## Symptom

Agent sessions rewrote large prompt-cache sections after loading tools or starting another session with a similar prompt.

## Root cause

Loading a tool mutated the Anthropic tools prefix and cache marker. The single system block also contained session-specific instructions.

## Fix

Declare supported tools as deferred upfront and load them by reference without changing the tools array. Split shared and session-specific prompt text into separate cache blocks and preserve the joined prompt for other providers.

## How it was found

Request-body diffs and development cache usage showed writes after tool loads and missed reuse between sessions.

## Prevention

`crates/agent/src/model/anthropic_prompt_layout/test.rs` checks layout rules, and `crates/agent/src/test/agent_loop/test_prompt_cache.rs` covers routed prompt-cache behavior.

## Prior art

None found.
