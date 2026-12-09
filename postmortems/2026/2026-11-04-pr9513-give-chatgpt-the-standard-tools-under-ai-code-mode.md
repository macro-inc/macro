---
pr: 9513
title: "fix(mcp): give ChatGPT the standard tools under ai-code-mode"
date: 2026-11-04
area: "mcp"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/public_mcp/tool_service.rs"
  - "services/agent_harness_service/src/public_mcp/tool_service/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): give ChatGPT the standard tools under ai-code-mode

[#9513](https://github.com/macro-inc/macro/pull/9513), merged 2026-11-04.

## Symptom

The public MCP connection offered generic code tools to ChatGPT for flagged users, conflicting with its standard tool requirements.

## Root cause

`AuthenticatedToolService::tool_mode` selected the tool mode without checking the OAuth client. The standard registry also exposed code and delegation tools.

## Fix

Select standard mode for ChatGPT and OAuth clients without a recorded name. Filter code execution and open-ended delegation tools from listing and invocation for those callers.

## How it was found

_not recorded_

## Prevention

Add standard listing and hidden invocation coverage under `services/agent_harness_service/src/public_mcp/tool_service/test.rs`.

## Prior art

- [#8950](https://github.com/macro-inc/macro/pull/8950): Earlier change to list only code-mode tools on the public server for flagged clients.
