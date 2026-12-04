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
source: backfilled
---

# fix(mcp): refuse native tools called by name in code mode

[#10473](https://github.com/macro-inc/macro/pull/10473), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In code mode the public MCP lists only `ExecuteCode`, `DescribeCodeTools` and `ReadCodeDocs`, but `call_tool` still ran any native tool a client named, so what was listed was not what could be called.

## Fix

- In code mode (a code runner is configured and the caller is not ChatGPT), a call to a tool outside the code-mode set is refused with a not-found error that points at `ExecuteCode`.
- ChatGPT callers (including tokens with no recorded client) and deployments without a code runner keep calling native tools directly.
- Two native tools have no SDK route, so code-mode clients can no longer reach them: `CreateChannelMediaUpload` (an MCP client's local-file upload) and `IssueBotCredential`. Neither was listed to code-mode clients.
- By-name usage count is unknown: the public MCP handler spans do not record the tool name or the client.
- `services/agent_harness_service/AGENTS.md`, the agent guide and the design note no longer say native tools stay callable.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
