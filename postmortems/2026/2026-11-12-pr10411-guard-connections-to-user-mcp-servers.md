---
pr: 10411
title: "fix(mcp): guard connections to user MCP servers"
date: 2026-11-12
area: "mcp"
crates:
  - "agent_egress"
  - "agent_harness_service"
  - "ai_tools"
  - "mcp_client"
  - "mcp_select"
  - "src"
paths:
  - "Cargo.lock"
  - "crates/agent_egress/AGENTS.md"
  - "crates/agent_egress/src/outbound/actor_mcp.rs"
  - "crates/agent_egress/src/outbound/actor_mcp/test.rs"
  - "crates/agent_egress/src/outbound/custom_mcp.rs"
  - "crates/agent_egress/src/outbound/custom_mcp/test.rs"
  - "crates/agent_egress/src/outbound/forwarder.rs"
  - "crates/agent_egress/src/outbound/forwarder/test.rs"
  - "crates/ai_tools/src/build_context.rs"
  - "crates/mcp_client/AGENTS.md"
  - "crates/mcp_client/Cargo.toml"
  - "crates/mcp_client/src/domain/models/server.rs"
  - "crates/mcp_client/src/domain/ports.rs"
  - "crates/mcp_client/src/domain/service/server_access.rs"
  - "crates/mcp_client/src/domain/service/server_access/test.rs"
  - "crates/mcp_client/src/domain/service/server_directory.rs"
  - "crates/mcp_client/src/domain/service/toolset.rs"
  - "crates/mcp_client/src/outbound/guarded_http.rs"
  - "crates/mcp_client/src/outbound/guarded_http/test.rs"
  - "crates/mcp_client/src/outbound/mod.rs"
  - "crates/mcp_client/src/outbound/oauth.rs"
  - "crates/mcp_client/src/outbound/oauth/test.rs"
  - "crates/mcp_select/src/lib.rs"
  - "crates/mcp_select/src/test.rs"
  - "services/agent_harness_service/src/cognition/api/context/test.rs"
  - "services/agent_harness_service/src/cognition/server.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(mcp): guard connections to user MCP servers

[#10411](https://github.com/macro-inc/macro/pull/10411), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

User-configured MCP connections shared HTTP paths that did not enforce a destination address policy.

## Fix

The MCP client introduces guarded HTTP transport and applies its address checks across custom server connections, OAuth, and agent egress. Hosted configurations restrict outbound destinations to public addresses.

## How it was found

_not recorded_

## Prevention

`mcp_client/src/outbound/guarded_http/test.rs` adds address policy coverage, and egress tests exercise the guarded client wiring.

## Prior art

None found.
