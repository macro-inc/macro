---
pr: 9210
title: "fix(agents): keep LoadTools-loaded tools callable across turns"
date: 2026-11-04
area: "agents"
crates:
  - "agent"
  - "agent_inmem"
  - "ai_tools"
  - "ai_toolset"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/agent_loop.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent/src/test/agent_loop/test_tool_search.rs"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
  - "crates/ai_tools/src/search_tools.rs"
  - "crates/ai_tools/src/search_tools/test.rs"
  - "crates/ai_toolset/AGENTS.md"
  - "crates/ai_toolset/src/tool_search.rs"
  - "crates/ai_toolset/src/tool_search/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): keep LoadTools-loaded tools callable across turns

[#9210](https://github.com/macro-inc/macro/pull/9210), merged 2026-11-04.

## Symptom

An agent could fail with an unknown-tool error after loading that tool on an earlier turn. Channel threads could then show the raw error as the assistant reply.

## Root cause

The rebuilt `Session` only reloaded previously invoked tools. The in-memory runner emitted the raw failure as assistant text, which the channel harness used as the answer.

## Fix

Reload called and loaded tools from history using shared `ai_toolset::tool_search` response types, and preserve tool load associations for replay. Report a fixed stopped-turn message to the channel and keep the detailed failure in the RPC error.

## How it was found

_not recorded_

## Prevention

Add tool-history and cache cases in `crates/agent/src/test/agent_loop/test_tool_search.rs` and `test_prompt_cache.rs`, plus user-facing failure coverage in `agent_inmem/src/domain/agent/test.rs`.

## Prior art

- [#7646](https://github.com/macro-inc/macro/pull/7646): Earlier change to replay loaded tool references in the prompt cache.
