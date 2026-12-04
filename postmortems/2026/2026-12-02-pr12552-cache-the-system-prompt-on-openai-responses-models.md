---
pr: 12552
title: "fix(agent): cache the system prompt on OpenAI Responses models"
date: 2026-12-02
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/model/openai.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs"
severity: user-facing
source: enriched
---

# fix(agent): cache the system prompt on OpenAI Responses models

[#12552](https://github.com/macro-inc/macro/pull/12552), merged 2026-12-02.

## Symptom

Repeated GPT-6.2 Sol requests billed roughly 20,500 input tokens uncached even as the
rest of the conversation cached across turns.

## Root cause

Rig serialized the full system prompt into the Responses API's top-level `instructions`
field, which that model did not cache.

## Fix

`crates/agent/src/model/openai.rs` configures Responses requests to send the system
prompt as the first system item in `input`. The prompt can then participate in the
cached prefix.

## How it was found

Usage measurements showed a fixed uncached block, and a direct API probe isolated the
difference between instructions and system input.

## Prevention

`crates/agent/src/test/agent_loop/test_prompt_cache.rs` checks the Responses request
shape. `crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs` adds a
measurement path for OpenAI turns.

## Prior art

- [#8952](https://github.com/macro-inc/macro/pull/8952): Also restructures the system prompt for reuse across turns.
- [#7646](https://github.com/macro-inc/macro/pull/7646): Preserves the cached prompt prefix for another provider.
