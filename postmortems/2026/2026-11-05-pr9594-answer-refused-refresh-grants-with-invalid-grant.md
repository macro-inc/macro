---
pr: 9594
title: "fix(mcp): answer refused refresh grants with invalid_grant, not 502"
date: 2026-11-05
area: "mcp"
crates:
  - "fusionauth"
  - "mcp_auth_proxy"
paths:
  - "Cargo.lock"
  - "crates/fusionauth/AGENTS.md"
  - "crates/fusionauth/Cargo.toml"
  - "crates/fusionauth/src/apple.rs"
  - "crates/fusionauth/src/error.rs"
  - "crates/fusionauth/src/identity_provider.rs"
  - "crates/fusionauth/src/jwt.rs"
  - "crates/fusionauth/src/jwt/revoke.rs"
  - "crates/fusionauth/src/jwt/test.rs"
  - "crates/fusionauth/src/oauth.rs"
  - "crates/fusionauth/src/oauth/test.rs"
  - "crates/fusionauth/src/passwordless.rs"
  - "crates/fusionauth/src/user.rs"
  - "deny.toml"
  - "services/mcp_auth_proxy/AGENTS.md"
  - "services/mcp_auth_proxy/Cargo.toml"
  - "services/mcp_auth_proxy/README.md"
  - "services/mcp_auth_proxy/src/domain/ports.rs"
  - "services/mcp_auth_proxy/src/domain/service.rs"
  - "services/mcp_auth_proxy/src/domain/service/test.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
  - "services/mcp_auth_proxy/src/outbound/fusionauth.rs"
  - "services/mcp_auth_proxy/src/outbound/fusionauth/test.rs"
  - "services/mcp_auth_proxy/src/test_support.rs"
severity: user-facing
source: enriched
---

# fix(mcp): answer refused refresh grants with invalid_grant, not 502

[#9594](https://github.com/macro-inc/macro/pull/9594), merged 2026-11-05.

## Symptom

The MCP token endpoint returned HTTP 502 for a refused refresh grant, causing clients to retry the unusable grant.

## Root cause

The FusionAuth client collapsed an upstream `invalid_grant` response into `Generic`, and the auth proxy mapped that to an upstream failure.

## Fix

`fusionauth/src/oauth.rs` preserves OAuth error reasons so the proxy can return `invalid_grant`. The patch also keeps credential fields out of tracing and updates upstream revocation handling.

## How it was found

A service 5xx alert led to `/token` failures and an upstream `refresh_token_not_found` response.

## Prevention

`crates/fusionauth/src/oauth/test.rs` and `services/mcp_auth_proxy/src/inbound/axum_router/test.rs` cover refresh errors. `crates/fusionauth/src/jwt/test.rs` adds revocation coverage.

## Prior art

None found.
