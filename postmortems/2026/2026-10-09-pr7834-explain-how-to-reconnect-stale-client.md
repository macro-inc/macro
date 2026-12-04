---
pr: 7834
title: "fix(mcp): explain how to reconnect stale client registrations"
date: 2026-10-09
area: "mcp"
crates:
  - "mcp_auth_proxy"
paths:
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): explain how to reconnect stale client registrations

[#7834](https://github.com/macro-inc/macro/pull/7834), merged 2026-10-09.

## Symptom

Older MCP connections failed authorization with HTTP 400 `unknown client_id` and showed no way to recover.

## Root cause

Clients registered before persistence was added could reuse cached IDs that were absent from the server's registration store.

## Fix

`axum_router.rs` preserves HTTP 400 for `StartAuthorizationError::UnknownClient` and explains how to remove and reconnect the stale integration. The response calls out why retrying sign-in alone can reuse the registration.

## How it was found

_not recorded_

## Prevention

`services/mcp_auth_proxy/src/inbound/axum_router/test.rs` checks the recovery response.

## Prior art

- [#6084](https://github.com/macro-inc/macro/pull/6084): Added validation against registered clients.
