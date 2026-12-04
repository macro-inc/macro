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
source: backfilled
---

# fix(agent): restore canonical tool names during history replay

[#8289](https://github.com/macro-inc/macro/pull/8289), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

After an in-process agent restarts, history replay uses each ACP tool call's
human-readable title as its model-facing function name. MCP tools can supply
titles such as `Search Slack`, which OpenAI rejects as an invalid function
name. Even a title without spaces can identify the wrong tool.

This bug was found while investigating the reported `input[2].name` failure
in session `01a154c8-e474-7cc0-9ccb-4f9b22830eed`. Its original transcript is
not available to this investigation yet, so the particular offending tool
has not been verified.

## Fix

- Restore the canonical name from the existing `_meta.macro.toolName` field,
  preserving the title fallback for older frames without name metadata.
- Add a regression covering an MCP display title with spaces and verifying
  the replayed call and response keep their canonical name, arguments,
  result, and correlation ID.
- Document the replay naming contract in the crate guide and module docs.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
