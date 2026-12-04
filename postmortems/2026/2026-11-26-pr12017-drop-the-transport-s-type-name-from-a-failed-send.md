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
source: backfilled
---

# fix(mcp): drop the transport's type name from a failed send's error

[#12017](https://github.com/macro-inc/macro/pull/12017), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

When an MCP tool call can't be sent (for example, the server didn't answer), rmcp reports `ServiceError::TransportSend` and names the transport by its Rust type. That type is about 2.4 KB of nested generics: `WorkerTransport<StreamableHttpClientWorker<EgressMcpClient<EgressServiceImpl<…>>>>`. `mcp_toolset` passed the whole display string to the model and the session transcript as the tool's error. Over the last 7 days (read replica, counts only) this text appeared 53 times in 30 sessions. In each case the useful part, such as `upstream did not answer`, was at the very end.

## Fix

- `crates/mcp_toolset/src/toolset.rs`: a failed send now reads `tool call failed: the MCP server call failed: <rmcp's inner error>`. Every other `ServiceError` reads as rmcp words it. The inner error was already part of the old message, so no new text appears.
- `crates/mcp_toolset/src/toolset/test.rs`: covers both cases.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
