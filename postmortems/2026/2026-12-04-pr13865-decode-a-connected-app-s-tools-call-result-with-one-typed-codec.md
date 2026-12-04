---
pr: 13865
title: "fix(agent-harness): decode a connected app's tools/call result with one typed codec"
date: 2026-12-04
area: "agent-harness"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/code_mode/connected_apps.rs"
  - "services/agent_harness_service/src/code_mode/connected_apps/test.rs"
  - "services/agent_harness_service/src/code_mode/teammate_apps.rs"
severity: user-facing
source: written
---

# fix(agent-harness): decode a connected app's tools/call result with one typed codec

[#13865](https://github.com/macro-inc/macro/pull/13865), merged 2026-12-04.

## Symptom

A connected app whose `tools/call` result carried a non-boolean `isError`
(such as the string `"true"`) reached a code-mode program as a successful
call.

## Root cause

Session connected apps and a teammate's own apps each decoded the result by
hand with `result["isError"].as_bool().unwrap_or(false)`, which reads any
wrongly typed value as `false`.

## Fix

One shared `called_tool_result` decodes the reply into rmcp's
`CallToolResult`. `isError` defaults to `false` only when absent, per the MCP
spec; a wrongly typed value or a reply that breaks the result shape is a
decode error, answered as an unreachable connected app.

## How it was found

Code reading during a duplication audit.

## Prevention

Unit tests for a full result, an absent `isError`, and a non-boolean
`isError`. Both callers share the codec, so they cannot drift.

## Prior art

- [#9601](https://github.com/macro-inc/macro/pull/9601) introduced the hand
  decode in code mode; [#12689](https://github.com/macro-inc/macro/pull/12689)
  copied it for teammate apps. Lesson: decode protocol replies through the
  protocol crate's types, not `Value` indexing.
- [#10308](https://github.com/macro-inc/macro/pull/10308) mapped upstream
  failures to `ConnectedAppUnreachable`; a malformed reply reuses that answer.
