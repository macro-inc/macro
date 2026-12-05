---
pr: 9329
title: "fix(agents): label agent edit cursors with the agent's own name"
date: 2026-11-03
area: "agents"
crates:
  - "agent_harness_service"
  - "ai-editing-worker"
  - "ai_tools"
paths:
  - "Cargo.lock"
  - "crates/ai_tools/Cargo.toml"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/ai_tools/src/tool_context/agent_name.rs"
  - "crates/ai_tools/src/tool_context/agent_name/test.rs"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/public_mcp/tool_service.rs"
  - "services/ai-editing-worker/AI_EDITING.md"
  - "services/ai-editing-worker/scripts/typer.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/awareness-source.test.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/awareness-source.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/peer-pool.test.ts"
  - "services/ai-editing-worker/src/ai-editing/awareness/peer-pool.ts"
  - "services/ai-editing-worker/src/editing-workspace.ts"
  - "services/ai-editing-worker/src/endpoints/edit.ts"
  - "services/ai-editing-worker/src/run-edit.ts"
severity: user-facing
source: enriched
---

# fix(agents): label agent edit cursors with the agent's own name

[#9329](https://github.com/macro-inc/macro/pull/9329), merged 2026-11-03.

## Symptom

A live cursor for an agent edit could show a team member's first name instead of the agent's name.

## Root cause

The MCP tool context did not resolve the authenticated agent's name, and the editing worker fell back to a hardcoded list when no editor was supplied.

## Fix

`tool_context/agent_name.rs` resolves the writing agent through the bot service. The editing worker removes the hardcoded fallback and labels its peers from editor information.

## How it was found

_not recorded_

## Prevention

`crates/ai_tools/src/tool_context/agent_name/test.rs` covers name resolution, and the editing worker awareness tests cover peer labels.

## Prior art

- [#6965](https://github.com/macro-inc/macro/pull/6965): added initiating-agent attribution for document edits.
