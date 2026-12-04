---
pr: 12017
title: "fix(mcp): drop the transport's type name from a failed send's error"
date: 2026-11-26
area: "mcp"
crates:
  - "mcp_toolset"
paths:
  - "crates/mcp_toolset/src/toolset.rs"
  - "crates/mcp_toolset/src/toolset/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): drop the transport's type name from a failed send's error

[#12017](https://github.com/macro-inc/macro/pull/12017), merged 2026-11-26.

## Symptom

A failed MCP tool send put a long Rust transport type in the model error and session transcript.

## Root cause

In `mcp_toolset/src/toolset.rs`, `RemoteMcpToolSet` forwarded the full display string for `ServiceError::TransportSend`.

## Fix

Format transport send errors with their inner message through `call_error`. Preserve the existing formatting for other service errors.

## How it was found

Transcript counts found repeated transport type dumps, and the new test reproduced the original message.

## Prevention

Add formatting coverage in `crates/mcp_toolset/src/toolset/test.rs`.

## Prior art

None found.
