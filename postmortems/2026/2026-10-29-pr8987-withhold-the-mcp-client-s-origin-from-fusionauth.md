---
pr: 8987
title: "fix(mcp): withhold the MCP client's origin from FusionAuth on authorize"
date: 2026-10-29
area: "mcp"
crates:
  - "mcp_auth_proxy"
paths:
  - "services/mcp_auth_proxy/AGENTS.md"
  - "services/mcp_auth_proxy/README.md"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): withhold the MCP client's origin from FusionAuth on authorize

[#8987](https://github.com/macro-inc/macro/pull/8987), merged 2026-10-29.

## Symptom

MCP sign-in from some loopback clients failed with the identity provider's “Invalid origin uri” response.

## Root cause

The browser carried the client-page referrer across the broker redirect. The upstream provider compared it to its application origin allowlist independently of the broker's registered redirect checks.

## Fix

Set `Referrer-Policy: no-referrer` on the broker authorization redirect in `mcp_auth_proxy/src/inbound/axum_router.rs`. Keep registered redirect URI validation at the broker.

## How it was found

The provider rejected a loopback client, and a browser redirect test confirmed the upstream referrer behavior.

## Prevention

Add loopback, trusted HTTPS, and unregistered redirect coverage in `mcp_auth_proxy/src/inbound/axum_router/test.rs`.

## Prior art

- [#6084](https://github.com/macro-inc/macro/pull/6084): Added registered-client redirect URI validation in the broker.
