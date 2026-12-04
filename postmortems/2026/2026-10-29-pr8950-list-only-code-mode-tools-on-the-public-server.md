---
pr: 8950
title: "fix(mcp): list only code mode tools on the public server"
date: 2026-10-29
area: "mcp"
crates:
  - "agent_harness_service"
  - "ai_tools"
paths:
  - "crates/ai_tools/src/lib.rs"
  - "crates/ai_tools/src/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/design/public-mcp-code-mode.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/main.rs"
  - "services/agent_harness_service/src/public_mcp.rs"
  - "services/agent_harness_service/src/public_mcp/code_mode_instructions.md"
  - "services/agent_harness_service/src/public_mcp/tool_service.rs"
  - "services/agent_harness_service/src/public_mcp/tool_service/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): list only code mode tools on the public server

[#8950](https://github.com/macro-inc/macro/pull/8950), merged 2026-10-29.

## Symptom

Code-mode clients of the public MCP server saw native tools alongside the code-mode entrypoints in `tools/list`.

## Root cause

`AuthenticatedToolService::tool_definitions_for` chained the reduced native collection with `user_toolset()` for code mode. Its old HTTP test used an empty native collection.

## Fix

`tool_definitions_for` lists only the code-mode toolset on that surface and initialization supplies code-mode instructions. `ai_tools` removes the unused `tools_for_mcp_code_mode` helper.

## How it was found

_not recorded_

## Prevention

`services/agent_harness_service/src/public_mcp/tool_service/test.rs` exercises code-mode discovery with a nonempty native tool collection.

## Prior art

None found.
