---
pr: 5153
title: "fix(mcp): request explicit OAuth scopes for Linear's MCP connector"
date: 2026-07-23
area: "mcp"
crates:
  - "mcp_client"
  - "src"
paths:
  - "crates/mcp_client/src/domain/provider_registry/mod.rs"
  - "crates/mcp_client/src/domain/provider_registry/test.rs"
  - "crates/mcp_client/src/domain/service/oauth.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): request explicit OAuth scopes for Linear's MCP connector

[#5153](https://github.com/macro-inc/macro/pull/5153), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Requests explicit `read write` scopes during DCR for Linear's MCP server instead of an empty scope list, avoiding a scope mismatch between what mcp.linear.app records as approved and what it actually grants downstream.

Ticket: https://macro.com/app/task/019f9127-ff4e-7865-ad3a-6ec6651763e9

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
