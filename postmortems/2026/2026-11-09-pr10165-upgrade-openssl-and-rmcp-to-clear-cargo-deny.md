---
pr: 10165
title: "fix(deps): upgrade openssl and rmcp to clear cargo-deny advisories"
date: 2026-11-09
area: "deps"
crates:
  - "agent_egress"
  - "agent_harness_service"
  - "agent_inmem"
  - "agent_preview"
  - "mcp_client"
  - "mcp_toolset"
  - "src"
  - "workspace-hack"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/agent_egress/src/outbound/actor_mcp.rs"
  - "crates/agent_egress/src/outbound/actor_mcp/test.rs"
  - "crates/agent_egress/src/outbound/actor_mcp/traced_client.rs"
  - "crates/agent_inmem/src/outbound/egress_mcp.rs"
  - "crates/agent_preview/src/inbound/toolset.rs"
  - "crates/mcp_client/src/domain/models/call_tool_result.rs"
  - "crates/mcp_client/src/domain/models/call_tool_result/test.rs"
  - "crates/mcp_client/src/domain/models/server.rs"
  - "crates/mcp_client/src/outbound/oauth.rs"
  - "crates/mcp_toolset/src/call_tool_result.rs"
  - "crates/mcp_toolset/src/call_tool_result/test.rs"
  - "crates/mcp_toolset/src/lib.rs"
  - "crates/workspace-hack/Cargo.toml"
  - "services/agent_harness_service/src/internal_mcp.rs"
  - "services/agent_harness_service/src/public_mcp.rs"
  - "services/agent_harness_service/src/public_mcp/markdown_images.rs"
  - "services/agent_harness_service/src/public_mcp/tool_response.rs"
  - "services/agent_harness_service/src/public_mcp/tool_service.rs"
  - "services/agent_harness_service/src/public_mcp/tool_service/test.rs"
severity: user-facing
source: enriched
---

# fix(deps): upgrade openssl and rmcp to clear cargo-deny advisories

[#10165](https://github.com/macro-inc/macro/pull/10165), merged 2026-11-09.

## Symptom

Cargo Deny failed on changes that touched the lockfile after two dependency advisories were published.

## Root cause

The lockfile used affected OpenSSL and RMCP versions.

## Fix

`Cargo.lock` upgrades OpenSSL to 0.10.82, and the workspace upgrades RMCP to 3.9.0. MCP callers switch to the upgraded library's client and model APIs.

## How it was found

Cargo Deny reported the published advisories.

## Prevention

`crates/agent_egress/src/outbound/actor_mcp/test.rs` and `crates/mcp_client/src/domain/models/call_tool_result/test.rs` adapt existing coverage to the updated RMCP API.

## Prior art

None found.
