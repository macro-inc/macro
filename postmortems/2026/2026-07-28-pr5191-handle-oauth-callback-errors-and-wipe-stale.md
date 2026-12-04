---
pr: 5191
title: "fix(mcp): handle OAuth callback errors and wipe stale Linear credentials"
date: 2026-07-28
area: "mcp"
crates:
  - "macro_db_client"
  - "mcp_client"
  - "src"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/generated/schemas/mcpAuthCallbackParams.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/macro_db_client/migrations/20260724185232_wipe_linear_mcp_credentials.down.sql"
  - "crates/macro_db_client/migrations/20260724185232_wipe_linear_mcp_credentials.sql"
  - "crates/mcp_client/src/domain/service/toolset.rs"
  - "crates/mcp_client/src/inbound/axum_router.rs"
  - "crates/mcp_client/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): handle OAuth callback errors and wipe stale Linear credentials

[#5191](https://github.com/macro-inc/macro/pull/5191), merged 2026-07-28.

## Symptom

An OAuth provider rejection could fail without a useful callback response, and existing connections created before the token and scope fixes could no longer refresh.

## Root cause

The callback expected success parameters, while older connection rows retained invalid rotated credentials or missing scopes.

## Fix

`mcp_client/src/inbound/axum_router.rs` parses provider errors and reports them before checking success parameters. The credential migration removes affected rows so users can reconnect, and tool-call logs include the owning user for correlation.

## How it was found

_not recorded_

## Prevention

`mcp_client/src/inbound/axum_router/test.rs` covers success, rejection with and without a description, and error precedence over a stray code.

## Prior art

- [#5107](https://github.com/macro-inc/macro/pull/5107): Fixed persistence of rotated OAuth credentials.
- [#5153](https://github.com/macro-inc/macro/pull/5153): Corrected the OAuth scopes requested by the affected connector.
