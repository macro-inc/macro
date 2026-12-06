---
pr: 12016
title: "fix(agent): close a retried reply's announced tool calls at once"
date: 2026-11-26
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/accumulator.rs"
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/stream.rs"
  - "crates/agent/src/test/test_hook.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/agent.rs"
  - "crates/agent_inmem/src/domain/agent/test.rs"
severity: user-facing
source: enriched
---

# fix(agent): close a retried reply's announced tool calls at once

[#12016](https://github.com/macro-inc/macro/pull/12016), merged 2026-11-26.

## Symptom

A discarded model reply could leave an announced tool call pending alongside the retried call, and the old call could later appear failed.

## Root cause

Rig retried the entire reply when a call requested an unloaded tool, but the stream bridge had already announced other calls and never closed them.

## Fix

The agent stream emits `ToolCallDropped` for announced calls in the abandoned reply. The accumulator excludes that lifecycle event from saved message parts.

## How it was found

A scheduled session showed a stale pending call next to the active retry.

## Prevention

`crates/agent/src/test/test_hook.rs` and `crates/agent_inmem/src/domain/agent/test.rs` cover dropped calls during retry.

## Prior art

None found.
