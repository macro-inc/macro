---
pr: 10997
title: "fix(agent-sessions): refuse remote MCP tools in scoped sessions"
date: 2026-11-17
area: "agent-sessions"
crates:
  - "agent_harness_service"
  - "agent_inmem"
  - "mcp_toolset"
paths:
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/mcp.rs"
  - "crates/agent_inmem/src/domain/mcp/test.rs"
  - "crates/agent_inmem/src/domain/tool_gate.rs"
  - "crates/agent_inmem/src/outbound/approval_gate.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/outbound/rig_engine/test/code_tools.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/mcp_toolset/AGENTS.md"
  - "crates/mcp_toolset/src/toolset.rs"
  - "crates/mcp_toolset/src/toolset/test.rs"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/code_mode.rs"
  - "services/agent_harness_service/src/code_mode/test.rs"
  - "services/agent_harness_service/src/containers/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-sessions): refuse remote MCP tools in scoped sessions

[#10997](https://github.com/macro-inc/macro/pull/10997), merged 2026-11-17.

## Symptom

Scoped agent sessions could invoke connected-app MCP tools through the model's tool path.

## Root cause

`GatedToolSet` did not apply the scope rule to remote MCP tools or distinguish the internal server by registered identity.

## Fix

`GatedToolSet` asks the tool gate about remote tools, and `ScopedToolGate` denies them in scoped sessions or when scope is unavailable. Server exemption uses the registered identity from `RemoteMcpToolSet`.

## How it was found

_not recorded_

## Prevention

`crates/agent_inmem/src/outbound/rig_engine/test/code_tools.rs`, `crates/mcp_toolset/src/toolset/test.rs`, and `services/agent_harness_service/src/code_mode/test.rs` cover gating and server identity.

## Prior art

None found.
