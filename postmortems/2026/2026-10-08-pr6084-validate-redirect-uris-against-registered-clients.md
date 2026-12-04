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
source: backfilled
---

# fix(mcp_auth_proxy): validate redirect URIs against registered clients

[#6084](https://github.com/macro-inc/macro/pull/6084), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

<div><a href="https://cursor.com/agents/bc-8ed7a8b0-419f-49b7-b413-d8863fc13968?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-8ed7a8b0-419f-49b7-b413-d8863fc13968&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/mcp_auth_proxy/src/test_support.rs`

## Prior art

_not recorded_
