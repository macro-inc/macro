---
pr: 10435
title: "fix(mcp): open MCP sessions with a protocol version that has initialize"
date: 2026-11-12
area: "mcp"
crates:
  - "agent_egress"
  - "mcp_client"
  - "mcp_toolset"
  - "src"
paths:
  - "crates/agent_egress/src/outbound/actor_mcp.rs"
  - "crates/mcp_client/src/domain/models/server.rs"
  - "crates/mcp_client/src/domain/models/server/test.rs"
  - "crates/mcp_toolset/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): open MCP sessions with a protocol version that has initialize

[#10435](https://github.com/macro-inc/macro/pull/10435), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Since the rmcp 1.6 → 3.9 bump (#10165), `ClientConfig::default()` asks for protocol version 2026-07-28, which has no `initialize` call, but `serve` still opens every session with `initialize`. Servers that know that version refuse the handshake instead of negotiating down (JSON-RPC -32601 "Method not supported", -32022, HTTP 400 "invalid MCP protocol version header", or the session is closed), so those connected apps fail to connect. Servers that don't know the version negotiate down and keep working.

## Fix

- `mcp_client::client_info` and `mcp_toolset::client_info` pin `ProtocolVersion::LATEST_WITH_INITIALIZE` (2025-11-25), the newest version rmcp can handshake with `initialize`.
- `agent_egress`'s actor MCP transport was the one call site using `ClientConfig::default()`; it now uses `mcp_client`'s `client_info()`, so the pin lives in the client builders and not at each call site.
- Test `client_info_opens_with_a_protocol_version_that_has_initialize`: an in-process server that refuses `initialize` for versions without it. It fails with `-32601 Method not supported` without the pin. A second test notes that rmcp's own default is still a version without `initialize`, so the pin can be dropped when rmcp's default changes.
- Moving to the 2026-07-28 handshake properly (`server/discover` and per-request headers) is a separate, larger change in rmcp usage; this is the minimal correct fix until then.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
