---
pr: 2865
title: "fix(mcp): handle upstream oauth errors in callback"
date: 2026-04-24
area: "mcp"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
  - "rust/cloud-storage/mcp_auth_proxy/src/domain/models.rs"
  - "rust/cloud-storage/mcp_auth_proxy/src/domain/service.rs"
  - "rust/cloud-storage/mcp_auth_proxy/src/inbound/axum_router.rs"
severity: user-facing
source: enriched
---

# fix(mcp): handle upstream oauth errors in callback

[#2865](https://github.com/macro-inc/macro/pull/2865), merged 2026-04-24.

## Symptom

An OAuth callback that returned an error without an authorization code could fail before the client received the provider error.

## Root cause

The callback model in `mcp_auth_proxy/src/domain/models.rs` required a code and had no fields for the upstream error.

## Fix

The callback model makes the code optional and accepts the error and description. The service returns upstream errors to the client through the saved redirect, and `axum_router.rs` responds with a bad request when both code and error are absent.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
