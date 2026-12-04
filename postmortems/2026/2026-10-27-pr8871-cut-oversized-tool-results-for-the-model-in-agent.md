---
pr: 8871
title: "fix(agent): cut oversized tool results for the model in agent sessions"
date: 2026-10-27
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/convert.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/lib.rs"
  - "crates/agent/src/test/mod.rs"
  - "crates/agent/src/test/test_hook.rs"
  - "crates/agent/src/test/test_tool_result_limit.rs"
  - "crates/agent/src/tool_result_limit.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/rig_engine.rs"
severity: user-facing
source: enriched
---

# fix(agent): cut oversized tool results for the model in agent sessions

[#8871](https://github.com/macro-inc/macro/pull/8871), merged 2026-10-27.

## Symptom

Large tool responses could make in-memory agent turns fail with a generic internal error after the model rejected an overlong prompt.

## Root cause

The agent loop included complete tool responses in immediate model input and replayed history without a result budget.

## Fix

Add `ToolResultLimit` and apply it in the hook and `to_rig_messages_limited`. Retain the full result for incremental reads through `ReadToolResult`.

## How it was found

Production provider errors identified context overflows in the in-memory harness.

## Prevention

`crates/agent/src/test/test_tool_result_limit.rs` and `test_hook.rs` cover result limiting and the hook path.

## Prior art

None found.
