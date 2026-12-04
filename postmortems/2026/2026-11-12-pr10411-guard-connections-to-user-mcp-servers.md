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
source: backfilled
---

# fix(mcp): guard connections to user MCP servers

[#10411](https://github.com/macro-inc/macro/pull/10411), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Connections to a user's own MCP server dialled whatever URL its owner supplied with no check on the address reached. That covers the rmcp transport, OAuth discovery, registration and token refresh, and the agent egress forwarder. System proxies were honoured, and the MCP client followed reqwest's default redirects to any host. Token and registration endpoints come from server-supplied metadata, so they were unchecked as well.

## Fix

- `mcp_client::outbound::guarded_http` (new):
  - Non-public addresses are refused at the reqwest DNS resolver, on the addresses actually connected to. An answer is refused whole if any address in it is non-public, and IPv4-mapped or NAT64 IPv6 is judged as its IPv4 address.
  - IP-literal hosts never reach a resolver, so they are checked directly before sending.
  - `no_proxy` on every client.
- `McpHttp` holds two clients:
  - The transport client follows only same-origin 307/308, as rmcp's default does, with every hop re-resolving through the guard. It has no overall timeout, so event streams stay open.
  - An rmcp `OAuthHttpClient` checks every request URL, follows no redirects and caps response bodies at 1 MiB.
  - The custom OAuth client is needed because handing rmcp a prebuilt `reqwest::Client` skips its per-request check of IP-literal token and registration endpoints. rmcp's own client also honours proxies and allows private addresses when the server URL is itself private.
- `McpServerRecord::connect`, `OAuthService` and `server_access` take `&McpHttp` in place of `from_uri`, `reqwest::Client::new()` and `AuthorizationManager::new`. `McpToolSelector` and `WithCustomMcp` carry it. `ServerDirectory` judges IP-literal hosts with the same address check.
- `agent_egress`: `ReqwestForwarder` and `HttpActorMcpTransport` build their clients from the same builder and check IP-literal URLs. The forwarder still follows no redirects and has no timeout. Macro's own upstreams through the forwarder (MCP service, preview gateway, Pipedream, GitHub) are public addresses in deployed environments.
- Local development keeps working: `AddressPolicy::for_environment` lets `Environment::Local` reach loopback and private servers, and develop and production reach public addresses only. The harness builds one `McpHttp` in `main.rs` and shares it with cognition; `ai_tools::build_context` builds its own from its environment.
- OAuth dynamic client registration no longer follows redirects (rmcp's default asked to). A server that redirects its registration endpoint now fails registration with an error.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
