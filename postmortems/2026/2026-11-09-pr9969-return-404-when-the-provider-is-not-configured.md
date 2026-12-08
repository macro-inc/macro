---
pr: 9969
title: "fix(web-search): return 404 when the provider is not configured"
date: 2026-11-09
area: "web-search"
crates:
  - "sdk"
  - "web"
  - "web_search"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-cognition/openapi.json"
  - "crates/web_search/AGENTS.md"
  - "crates/web_search/src/inbound/axum_router.rs"
  - "crates/web_search/src/inbound/axum_router/test.rs"
  - "packages/sdk/generated/cognition/types.gen.ts"
  - "packages/sdk/specs/cognition.json"
severity: user-facing
source: enriched
---

# fix(web-search): return 404 when the provider is not configured

[#9969](https://github.com/macro-inc/macro/pull/9969), merged 2026-11-09.

## Symptom

Web search and fetch returned HTTP 503 when their provider was unconfigured.

## Root cause

In `web_search/src/inbound/axum_router.rs`, the error mapper grouped `NotConfigured` with throttling.

## Fix

The router maps missing configuration to HTTP 404 while preserving `web_search_not_configured`. It lowers the log level and updates the generated API contracts.

## How it was found

_not recorded_

## Prevention

`web_search/src/inbound/axum_router/test.rs` checks that both routes return 404 with the stable error code.

## Prior art

None found.
