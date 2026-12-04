---
pr: 4324
title: "fix(mcp): default port"
date: 2026-06-24
area: "mcp"
crates: []
paths:
  - "rust/cloud-storage/mcp_service/src/config.rs"
severity: user-facing
source: enriched
---

# fix(mcp): default port

[#4324](https://github.com/macro-inc/macro/pull/4324), merged 2026-06-24.

## Symptom

_not recorded_

## Root cause

The MCP service declared 8090 as its fallback listen port in `mcp_service/src/config.rs`.

## Fix

Change the default port to 8080. Update the configuration field's documentation to match.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
