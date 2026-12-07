---
pr: 10427
title: "fix(agents): end a stopped turn whose tool call awaits approval"
date: 2026-11-12
area: "agents"
crates:
  - "agent_inmem"
  - "mcp_toolset"
paths:
  - "Cargo.lock"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/approval_gate/test.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/mcp_toolset/AGENTS.md"
  - "crates/mcp_toolset/Cargo.toml"
  - "crates/mcp_toolset/src/toolset.rs"
  - "crates/mcp_toolset/src/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): end a stopped turn whose tool call awaits approval

[#10427](https://github.com/macro-inc/macro/pull/10427), merged 2026-11-12.

## Symptom

Stop could leave an agent turn running while a tool call waited for owner approval.

## Root cause

The loop awaited running tools, but neither the in-process approval hold nor the remote call watched the turn's cancellation token.

## Fix

Race native approval and remote MCP dispatch against cancellation in `rig_engine.rs` and `mcp_toolset/src/toolset.rs`. Abandoning the waiting call cancels its approval and lets the stopped turn finish.

## How it was found

End-to-end testing of the approval workflow exposed the stuck turn.

## Prevention

`crates/agent_inmem/src/outbound/approval_gate/test.rs` and `outbound/rig_engine/test.rs` check cancellation and rejection of approval after the turn ends.

## Prior art

- [#10311](https://github.com/macro-inc/macro/pull/10311): End-to-end coverage for it exposed the held-call stop failure.
