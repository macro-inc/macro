---
pr: 10473
title: "fix(mcp): refuse native tools called by name in code mode"
date: 2026-11-12
area: "mcp"
crates:
  - "agent_harness_service"
paths:
  - "docs/agent-guide/ai-chat.md"
  - "docs/design/public-mcp-code-mode.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/public_mcp/tool_service.rs"
  - "services/agent_harness_service/src/public_mcp/tool_service/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): refuse native tools called by name in code mode

[#10473](https://github.com/macro-inc/macro/pull/10473), merged 2026-11-12.

## Symptom

Public MCP code mode could execute native tools by name even though it listed only code-mode tools.

## Root cause

The list path selected a code-mode tool set, but the call path still dispatched arbitrary native tools.

## Fix

Check code-mode eligibility when handling `call_tool` and return not found for calls outside that set. Preserve direct native dispatch for clients and deployments using direct tools.

## How it was found

_not recorded_

## Prevention

Added dispatch coverage in `agent_harness_service/src/public_mcp/tool_service/test.rs`.

## Prior art

- [#8950](https://github.com/macro-inc/macro/pull/8950): Restricted public code-mode tool listing without applying the same restriction to calls.
