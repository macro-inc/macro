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
source: backfilled
---

# fix(deps): upgrade openssl and rmcp to clear cargo-deny advisories

[#10165](https://github.com/macro-inc/macro/pull/10165), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

`cargo deny check` now fails on every pull request that touches `Cargo.lock`,
because two advisories were published against versions we lock:

- RUSTSEC-2026-0463: `openssl` 0.10.76. `aes::unwrap_key` checks its output
  buffer with an inverted assertion and can write past its end. Fixed in
  0.10.78.
- RUSTSEC-2026-0462: `rmcp` 1.7.0. The built-in Streamable HTTP clients read
  non-streaming response bodies with no size limit, so a malicious MCP server
  can exhaust memory, even during `initialize`. Fixed in 3.9.0, which caps JSON
  bodies at 16 MiB and error bodies at 64 KiB.

## Fix

- `openssl` 0.10.76 → 0.10.82 and `openssl-sys` 0.9.112 → 0.9.118, lockfile only.
- `rmcp` and `rmcp-macros` 1.7.0 → 3.9.0 in `[workspace.dependencies]`, with
  `crates/workspace-hack` regenerated. `sse-stream` moves 0.2.3 → 0.2.6 with it.
- Mechanical updates for the rmcp 2.x and 3.x API changes, with no change to
  how our code behaves:
  - `Content` is now `ContentBlock`, an enum with no `.raw` wrapper, and
    `RawResource` is now `Resource`.
  - `ServerHandler::call_tool` returns `CallToolResponse`. Our handlers still
    build a `CallToolResult` and convert it with `.into()`
    (`CallToolResponse::Complete`).
  - `StreamableHttpServerConfig::stateful_mode` is renamed to
    `legacy_session_mode`. Our servers keep it `false`, so they stay stateless,
    and rmcp always serves the new protocol version statelessly.
  - `StreamableHttpClient::get_stream` takes an optional session id. This
    affects the traced client in `agent_egress` and the egress-backed client in
    `agent_inmem`.
  - `AuthorizationManager::discover_metadata` is now
    `resolve_metadata().metadata` (`mcp_client` OAuth).
  - The deprecated `ClientInfo` and `ServerInfo` aliases are renamed to
    `ClientConfig` and `ServerConfig`, and `SseStream::from_byte_stream` to
    `from_bytes_stream`.

Behavior that changes inside rmcp itself:

- Remote MCP OAuth now rejects authorization-server metadata that has no
  `issuer`, or whose `issuer` does not match the discovery URL (RFC 8414). It
  also rejects metadata that lists PKCE methods without S256. Servers that
  follow the spec are unaffected. Ones that don't, and that used to connect,
  will now fail authorization. This PR leaves those checks on, which is the
  default.
- OAuth metadata discovery now refuses hosts that resolve to private or
  link-local addresses unless the MCP server URL is itself one.
- Our MCP servers can now negotiate the `2026-07-28` protocol version
  (per-request metadata, no `initialize` handshake) with clients that ask for
  it. Older clients negotiate as before.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
