---
pr: 11604
title: "fix(mcp): give code-mode clients code-mode instructions on server/discover"
date: 2026-11-22
area: "mcp"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/AGENTS.md"
  - "services/agent_harness_service/src/internal_mcp.rs"
  - "services/agent_harness_service/src/public_mcp/direct_tools_instructions.md"
  - "services/agent_harness_service/src/public_mcp/tool_service.rs"
  - "services/agent_harness_service/src/public_mcp/tool_service/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): give code-mode clients code-mode instructions on server/discover

[#11604](https://github.com/macro-inc/macro/pull/11604), merged 2026-11-22.

## Symptom

Code-mode public MCP clients received instructions for direct tools the server did not list for them.

## Root cause

`server/discover` returned generic direct-tool text from `get_info()` instead of using the authenticated client's mode.

## Fix

`public_mcp/tool_service.rs` uses the same mode-specific instruction function for `initialize` and `server/discover`. Discovery is private to the caller, and the supported protocol versions are capped.

## How it was found

A logging proxy recorded a client starting with discovery and receiving direct instructions followed by a code-mode tool list.

## Prevention

`services/agent_harness_service/src/public_mcp/tool_service/test.rs` adds `every_handshake_describes_the_listed_tools` across caller types and protocol versions.

## Prior art

- [#8950](https://github.com/macro-inc/macro/pull/8950): Restricted the public code-mode tool list to the code-mode entrypoints.
