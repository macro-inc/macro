---
pr: 8289
title: "fix(agent): restore canonical tool names during history replay"
date: 2026-10-19
area: "agent"
crates:
  - "agent_inmem"
paths:
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/replay.rs"
  - "crates/agent_inmem/src/domain/replay/test.rs"
severity: user-facing
source: enriched
---

# fix(agent): restore canonical tool names during history replay

[#8289](https://github.com/macro-inc/macro/pull/8289), merged 2026-10-19.

## Symptom

After an in-process agent restarted, replay could fail with a model request validation error on a function name.

## Root cause

`agent_inmem/src/domain/replay.rs` used the ACP display title as the function name, even for MCP titles containing spaces or other differences.

## Fix

Replay uses `_meta.macro.toolName` when present. Older frames without that metadata fall back to their title.

## How it was found

The issue was identified while investigating a reported model error on `input[2].name`. The specific tool in that transcript was unverified.

## Prevention

`crates/agent_inmem/src/domain/replay/test.rs` covers a spaced title and preservation of the canonical name, arguments, result, and correlation ID.

## Prior art

None found.
