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
source: backfilled
---

# fix(agents): label agent edit cursors with the agent's own name

[#9329](https://github.com/macro-inc/macro/pull/9329), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

When an agent edited a document, its live cursor could carry a team member's first name instead of the agent's. The ai-editing-worker labels cursors with the editor named in `POST /edit`. When a request named no editor, it fell back to a hardcoded list of team first names (`AI_NAMES`). Agents calling through the public MCP with an agent API token (self-hosted agents, coding agents) reached the edit tool with no name: the bot is user- or team-owned, so its name is not a compile-time constant, and the MCP host never looked it up.

## Fix

- **Worker** (`services/ai-editing-worker`): delete `AI_NAMES`. `PeerPool` labels every writer with one editor, so two writers in the same edit can't draw different names. An edit that names nobody runs as `Macro (AI)` (`DEFAULT_EDITOR_NAME`), the same default the canvas path and the web client use.
- **Public MCP** (`ai_tools::ToolServiceContext::for_caller`, now async): for an agent caller, read the bot's name through the bots service (`get_self`) and pass it on with `with_actor_name`, so the edit tools send the worker `editor: { name }`. First-party bots skip the lookup because their names are constants. A failed lookup logs a warning and the edit still runs, labelled `Macro (AI)`.

Decisions made without review:
- A failed name lookup does not fail the tool call. The name only labels a cursor, and blocking an edit over a label would be worse.
- The worker keeps `editor` optional so the worker and harness can deploy in either order.
- Agent avatars on cursors are out of scope: the cursor awareness protocol carries a name and a color, not an image.

Macro tasks:
- MACRO-4407

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/ai-editing-worker/src/ai-editing/awareness/awareness-source.test.ts`
- `services/ai-editing-worker/src/ai-editing/awareness/peer-pool.test.ts`

## Prior art

_not recorded_
