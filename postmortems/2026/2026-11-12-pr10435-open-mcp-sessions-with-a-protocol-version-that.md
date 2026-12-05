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
source: enriched
---

# fix(mcp): open MCP sessions with a protocol version that has initialize

[#10435](https://github.com/macro-inc/macro/pull/10435), merged 2026-11-12.

## Symptom

Some connected MCP servers rejected session setup with method or protocol errors after the library upgrade.

## Root cause

The default client advertised protocol 2026-07-28, but the transport still sent an `initialize` request, which that version does not support.

## Fix

`mcp_client/src/domain/models/server.rs` and `mcp_toolset/src/lib.rs` pin `LATEST_WITH_INITIALIZE`. `agent_egress/src/outbound/actor_mcp.rs` uses the same client configuration.

## How it was found

Server handshake responses reported unsupported methods or protocol headers, and some sessions closed.

## Prevention

`crates/mcp_client/src/domain/models/server/test.rs` exercises a server that rejects protocol versions without initialize.

## Prior art

- [#10165](https://github.com/macro-inc/macro/pull/10165): Upgraded the library and changed its default protocol.
