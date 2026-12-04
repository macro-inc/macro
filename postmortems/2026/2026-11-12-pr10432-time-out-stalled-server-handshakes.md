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
source: backfilled
---

# fix(mcp): time out stalled server handshakes

[#10432](https://github.com/macro-inc/macro/pull/10432), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Connecting a user's MCP server waited on the initialize handshake with no deadline. A turn connects every enabled server concurrently and waits for all of them. A server that accepted the request and never answered therefore held up tool loading for the whole turn.

## Fix

- `McpServerRecord::connect` runs only the initialize handshake under a 10 s deadline. The session it returns stays open as before, so long tool-call streams are unaffected. A healthy server answers initialize in well under a second.
- A stalled server now fails with a typed `HandshakeTimedOut`. `McpToolSet::new` logs it and skips that server like any other connect failure, and the other servers still load.
- The `connect` span records a `handshake` outcome: `completed`, `failed` or `timed_out`.
- Test: a loopback server accepts the initialize POST and never responds. Once the request lands, the test pauses tokio's clock and checks that connect returns `HandshakeTimedOut`. The test uses no sleeps or polling.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
