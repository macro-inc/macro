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
source: backfilled
---

# fix(mcp): handle OAuth callback errors and wipe stale Linear credentials

[#5191](https://github.com/macro-inc/macro/pull/5191), merged 2026-07-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Handles OAuth provider error responses in the MCP auth callback, adds user-scoped logging to connect/tool-call failures, and wipes all Linear mcp_servers rows stored before the OAuth persistence/scope fixes (#5107, #5153), which are permanently dead with no code path to detect or repair them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
