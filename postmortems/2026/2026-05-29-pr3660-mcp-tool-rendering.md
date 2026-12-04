---
pr: 3660
title: "fix: mcp tool rendering"
date: 2026-05-29
area: "repo"
crates: []
paths:
  - ".env-local.enc"
  - "js/lexical-service/Dockerfile"
  - "rust/cloud-storage/agent/src/agent_loop.rs"
  - "rust/cloud-storage/agent/src/hook.rs"
severity: user-facing
source: enriched
---

# fix: mcp tool rendering

[#3660](https://github.com/macro-inc/macro/pull/3660), merged 2026-05-29.

## Symptom

MCP calls did not render correctly in the agent stream.

## Root cause

`StreamBridge` lacked access to the toolset's routing metadata for resolving MCP service and display names.

## Fix

`agent_loop.rs` gives the bridge a `ToolRouter` backed by the toolset, and `hook.rs` uses it to label MCP calls. Local configuration adds the missing DCS setting and pins the Lexical service's Bun image.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
