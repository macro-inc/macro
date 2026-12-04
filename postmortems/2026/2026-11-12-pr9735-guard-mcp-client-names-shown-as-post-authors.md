---
pr: 9735
title: "fix(mcp): guard MCP client names shown as post authors"
date: 2026-11-12
area: "mcp"
crates:
  - "ai_toolset"
  - "mcp_auth_proxy"
paths:
  - "crates/ai_toolset/src/caller.rs"
  - "services/mcp_auth_proxy/Cargo.toml"
  - "services/mcp_auth_proxy/README.md"
  - "services/mcp_auth_proxy/src/domain.rs"
  - "services/mcp_auth_proxy/src/domain/access_token_clients.rs"
  - "services/mcp_auth_proxy/src/domain/access_token_clients/test.rs"
  - "services/mcp_auth_proxy/src/domain/client_name.rs"
  - "services/mcp_auth_proxy/src/domain/client_name/test.rs"
  - "services/mcp_auth_proxy/src/domain/service.rs"
  - "services/mcp_auth_proxy/src/domain/service/test.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): guard MCP client names shown as post authors

[#9735](https://github.com/macro-inc/macro/pull/9735), merged 2026-11-12.

## Symptom

A self-reported MCP client name could appear as a misleading post author label.

## Root cause

Dynamic registration stored client-provided display names without the shared normalization and reserved-name checks used by this fix.

## Fix

Introduce `ClientName` normalization and reserved-name validation in the MCP auth proxy. Apply it to registration, consent and token-to-client reads so existing display labels follow the same rules.

## How it was found

_not recorded_

## Prevention

Add client name, token lookup and registration tests under `services/mcp_auth_proxy/src/domain` and `inbound/axum_router/test.rs`.

## Prior art

- [#9360](https://github.com/macro-inc/macro/pull/9360): Started displaying registered client names as authors.
