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
source: backfilled
---

# fix(mcp): sanitize mangled MCP tool names for the provider pattern

[#5921](https://github.com/macro-inc/macro/pull/5921), merged 2026-08-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Sanitize `mcp__<server>__<tool>` names to `^[a-zA-Z0-9_-]{1,128}$` at the mangle site in both MCP stacks, so a connector display name containing a space (e.g. `Google Sheets`) no longer makes every request in the chat fail with a 400.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
