---
pr: 8952
title: "fix(agent-sessions): cache the system prompt across turns and restructure it"
date: 2026-10-28
area: "agent-sessions"
crates:
  - "agent"
  - "agent_inmem"
  - "prompt"
paths:
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/model/anthropic.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/opener.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/prompt/src/about_macro.rs"
  - "crates/prompt/src/agent_session.rs"
  - "crates/prompt/src/citations.rs"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/mentions.rs"
  - "crates/prompt/src/pull_requests.rs"
  - "crates/prompt/src/tool_usage.rs"
  - "crates/prompt/tests/compose.rs"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(agent-sessions): cache the system prompt across turns and restructure it

[#8952](https://github.com/macro-inc/macro/pull/8952), merged 2026-10-28.

## Symptom

Later code-mode turns reused little of the Anthropic prompt cache.

## Root cause

Per-turn SDK documentation changed the shared system block. Replayed tool calls also used different IDs from the live Anthropic calls.

## Fix

`SystemPrompt` appends turn-specific content after the stable parts. History replay preserves the original tool call IDs so the prefix matches subsequent calls.

## How it was found

A three-turn provider API run measured about 37% cached input on turn two before the change and 92% after.

## Prevention

`crates/agent/src/test/agent_loop/test_prompt_cache.rs` and `crates/agent_inmem/src/outbound/rig_engine/test.rs` cover cache-compatible prompts and tool replay.

## Prior art

- [#7646](https://github.com/macro-inc/macro/pull/7646): established the shared Anthropic cache prefix.
