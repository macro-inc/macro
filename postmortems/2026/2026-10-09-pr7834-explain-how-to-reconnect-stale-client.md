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
source: backfilled
---

# fix(mcp): explain how to reconnect stale client registrations

[#7834](https://github.com/macro-inc/macro/pull/7834), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Connections registered before #6084 have cached client IDs that were never persisted. Their authorization attempt currently stops at `unknown client_id`, with no recovery instructions.

Replace that response with instructions to remove the Macro MCP connection in the calling app, add it again, and sign in. Explain that retrying sign-in alone may reuse the stale registration. The response remains HTTP 400; client registration, callback allowlists, PKCE, and token bindings are unchanged.

Validation:
- `just check` passed inside Nix.
- Browser preview of the plain-text recovery message verified.
- `cargo test -p mcp_auth_proxy` passed inside Nix with SQLX_OFFLINE unset: 47 passed; 4 existing Redis integration tests ignored.

Hexagonal boundary checked: authorization policy remains in the domain service; only the inbound error response and its existing router test change.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
