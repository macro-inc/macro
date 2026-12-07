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
source: enriched
---

# fix(mcp): request explicit OAuth scopes for Linear's MCP connector

[#5153](https://github.com/macro-inc/macro/pull/5153), merged 2026-07-23.

## Symptom

Connecting to the Linear MCP integration could produce a mismatch between approved and granted OAuth scopes.

## Root cause

The dynamic client registration branch in `oauth.rs` passed an empty scope list to every server.

## Fix

`provider_registry/mod.rs` supplies explicit `read` and `write` scopes for Linear's MCP server. `oauth.rs` passes them during registration and records them in the registration result.

## How it was found

_not recorded_

## Prevention

`crates/mcp_client/src/domain/provider_registry/test.rs` verifies the explicit scopes for Linear and empty defaults for an unknown server.

## Prior art

None found.
