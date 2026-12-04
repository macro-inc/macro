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
source: backfilled
---

# fix(mcp): list only code mode tools on the public server

[#8950](https://github.com/macro-inc/macro/pull/8950), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Flagged public MCP clients were advertised **code mode plus the native Macro tools the SDK does not cover**. The intended external experience is code mode instead of that catalog: `tools/list` should expose only the code-mode entrypoints.

`tool_definitions_for` chained the reduced native set (`tools_for_mcp_code_mode()`) with `user_toolset()`. The old HTTP test used an empty native collection, so it never caught it.

MACRO-4189

## Fix

```
before: tools/list(Code) = reduced native catalog ∪ {ExecuteCode, DescribeCodeTools, ReadCodeDocs}
after:  tools/list(Code) = {DescribeCodeTools, ExecuteCode, ReadCodeDocs}
```

For flagged users, `initialize` replaces the standard tool-catalog instructions with code-mode instructions (no "direct tools remain…"). Execution is unchanged: hidden native tools stay callable on `tools/call` if a client already knows their names. Unflagged users and agent-session code mode (`tools_for_agent_code_mode`) are untouched.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
