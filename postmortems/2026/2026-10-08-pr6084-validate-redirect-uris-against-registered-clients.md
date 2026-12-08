---
pr: 6084
title: "fix(mcp_auth_proxy): validate redirect URIs against registered clients"
date: 2026-10-08
area: "mcp_auth_proxy"
crates:
  - "mcp_auth_proxy"
  - "mcp_service"
paths:
  - "services/mcp_auth_proxy/README.md"
  - "services/mcp_auth_proxy/src/domain.rs"
  - "services/mcp_auth_proxy/src/domain/models.rs"
  - "services/mcp_auth_proxy/src/domain/ports.rs"
  - "services/mcp_auth_proxy/src/domain/redirect_uri.rs"
  - "services/mcp_auth_proxy/src/domain/redirect_uri/test.rs"
  - "services/mcp_auth_proxy/src/domain/service.rs"
  - "services/mcp_auth_proxy/src/domain/service/test.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
  - "services/mcp_auth_proxy/src/lib.rs"
  - "services/mcp_auth_proxy/src/outbound/redis.rs"
  - "services/mcp_auth_proxy/src/outbound/redis/test.rs"
  - "services/mcp_auth_proxy/src/test_support.rs"
  - "services/mcp_service/src/config.rs"
  - "services/mcp_service/src/context.rs"
severity: user-facing
source: enriched
---

# fix(mcp_auth_proxy): validate redirect URIs against registered clients

[#6084](https://github.com/macro-inc/macro/pull/6084), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

The MCP OAuth proxy's redirect validation lacked a check against both the registered client's callback and the deployment policy.

## Fix

Add registered client storage and centralize URI policy in `domain/redirect_uri.rs`. In `domain/service.rs`, require the registered destination to satisfy the policy.

## How it was found

_not recorded_

## Prevention

Update the redirect URI, service, router, and Redis tests under `services/mcp_auth_proxy/src` for client registration and callback validation.

## Prior art

None found.
