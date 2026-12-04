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
source: backfilled
---

# fix(mcp): give code-mode clients code-mode instructions on server/discover

[#11604](https://github.com/macro-inc/macro/pull/11604), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

Code-mode MCP clients on the 2026-07-28 protocol were told to call direct tools (ReadContent, ContentSearch, ...) that the server doesn't list for them.

## Fix

`initialize` and `server/discover` now take the server instructions from one function of the caller's mode, discover's answer is private to the caller, and supported protocol revisions are capped at `NEWEST_PROTOCOL_VERSION` so an rmcp upgrade can't add an untested handshake. The internal MCP drops "even when code mode is disabled", which sent agents looking for a code-mode switch.

## How it was found

_not recorded_

## Prevention

New `every_handshake_describes_the_listed_tools` runs every handshake (`initialize` at each supported revision, `server/discover` at 2026-07-28) for API-key, agent, MCP-client, ChatGPT and nameless callers through the streamable HTTP service, and checks the instructions name exactly the tools that caller is listed (code mode) or only real direct tools (ChatGPT). It fails without the `discover` override (code-mode caller told about ReadContent, ContentSearch, ...) and passes with it. `cargo test -p agent_harness_service` passes. No test against a real client, by design.

## Prior art

_not recorded_
