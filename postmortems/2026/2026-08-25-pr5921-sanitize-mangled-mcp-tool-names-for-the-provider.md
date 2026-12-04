---
pr: 5921
title: "fix(mcp): sanitize mangled MCP tool names for the provider pattern"
date: 2026-08-25
area: "mcp"
crates:
  - "mcp_client"
  - "pipedream_mcp"
  - "src"
paths:
  - "Cargo.lock"
  - "crates/mcp_client/Cargo.toml"
  - "crates/mcp_client/src/domain/service/toolset.rs"
  - "crates/mcp_client/src/domain/service/toolset/test.rs"
  - "crates/pipedream_mcp/Cargo.toml"
  - "crates/pipedream_mcp/src/domain/service/toolset.rs"
  - "crates/pipedream_mcp/src/domain/service/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): sanitize mangled MCP tool names for the provider pattern

[#5921](https://github.com/macro-inc/macro/pull/5921), merged 2026-08-25.

## Symptom

A connector display name containing a space could cause every request in the chat to fail with a 400.

## Root cause

Both MCP stacks embedded raw server and tool names in provider-facing names. The provider validates the entire tool array against its character and length constraints.

## Fix

Sanitize and bound the segments at the mangle site in both `toolset.rs` implementations. Preserve valid names and keep the server and tool segments parseable.

## How it was found

_not recorded_

## Prevention

The MCP client `toolset/test.rs` checks unchanged valid names, replacement of spaces and punctuation, and preservation of the separator.

## Prior art

None found.
