---
pr: 10432
title: "fix(mcp): time out stalled server handshakes"
date: 2026-11-12
area: "mcp"
crates:
  - "mcp_client"
  - "src"
paths:
  - "crates/mcp_client/Cargo.toml"
  - "crates/mcp_client/src/domain/models/mod.rs"
  - "crates/mcp_client/src/domain/models/server.rs"
  - "crates/mcp_client/src/domain/models/server/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): time out stalled server handshakes

[#10432](https://github.com/macro-inc/macro/pull/10432), merged 2026-11-12.

## Symptom

A user MCP server that accepted a connection without completing initialization could hold up tool loading for the entire turn.

## Root cause

`McpServerRecord::connect` awaited initialization without a deadline, and tool loading waited for all enabled server connections.

## Fix

Wrap only initialization in a ten-second timeout and return `HandshakeTimedOut`. Tool loading can skip that server while healthy sessions stay open.

## How it was found

_not recorded_

## Prevention

Added stalled handshake coverage in `mcp_client/src/domain/models/server/test.rs`.

## Prior art

None found.
