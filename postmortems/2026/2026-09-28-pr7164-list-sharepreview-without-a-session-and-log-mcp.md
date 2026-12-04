---
pr: 7164
title: "fix(preview): list SharePreview without a session and log MCP failures"
date: 2026-09-28
area: "preview"
crates:
  - "agent_egress"
  - "agent_preview"
  - "preview_gateway"
paths:
  - "crates/agent_egress/src/domain/service.rs"
  - "crates/agent_preview/src/inbound/toolset.rs"
  - "crates/agent_preview/src/inbound/toolset/test.rs"
  - "services/preview_gateway/src/adapters.rs"
  - "services/preview_gateway/src/main.rs"
severity: user-facing
source: enriched
---

# fix(preview): list SharePreview without a session and log MCP failures

[#7164](https://github.com/macro-inc/macro/pull/7164), merged 2026-09-28.

## Symptom

Cloud agent clients could not discover `SharePreview` over MCP.

## Root cause

The preview toolset required session identity for `tools/list`, which clients call before invoking a tool. The forwarded request could also lack the expected host header.

## Fix

`agent_preview/src/inbound/toolset.rs` allows discovery before a session exists and retains session checks for tool execution. The preview gateway handles allowed forwarded hosts and logs session lookup and upstream errors.

## How it was found

_not recorded_

## Prevention

`crates/agent_preview/src/inbound/toolset/test.rs` covers sessionless discovery, forwarded host handling, and rejection of disallowed hosts.

## Prior art

- [#7159](https://github.com/macro-inc/macro/pull/7159): applied the same discovery and logging fix on an earlier branch.
