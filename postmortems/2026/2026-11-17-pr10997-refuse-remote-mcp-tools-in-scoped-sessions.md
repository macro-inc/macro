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
source: backfilled
---

# fix(agent-sessions): refuse remote MCP tools in scoped sessions

[#10997](https://github.com/macro-inc/macro/pull/10997), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A session scoped to send nothing (an accepted suggestion's run) could call the owner's connected-app MCP tools directly, as model tools.

## Fix

- **Engine check.** `GatedToolSet` (`crates/agent_inmem/src/rig_engine.rs`) now asks a new `NativeToolGate::refuse_remote_mcp` about every `mcp__<server>__` call whose server isn't the harness's internal one. The default answer is "allowed".
- **Harness refusal.** `ScopedToolGate` (`services/agent_harness_service/src/code_mode.rs`) refuses those calls in every scoped session (`NoSend` and `Generation`):
  - Reads are refused too, as code mode's route already does: a tool's `readOnlyHint` is its server's own claim.
  - If the scope can't be read, the call is refused.
  - Unscoped sessions behave as before, apart from the scope read each remote MCP call now makes, as native tools already do.
- **Internal server by identity.** `RemoteMcpToolSet::server_of` gives the name a tool's server registered under. `GatedToolSet` exempts only tools whose server is `macro_internal` by that name, never by the mangled segment, which a custom server named `macro_internal_` or `macro__internal` also mangles to. `dialable_servers` dials each name once, as its first entry, which is the harness's own, so an app slug repeating `macro_internal` is never dialed under it. A turn's code-mode check (`has_code_mode_tools`) uses the same identity.
- **Name pin.** A harness test holds `MACRO_INTERNAL_MCP_NAME` equal to the harness's `INTERNAL_MCP_NAME`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
