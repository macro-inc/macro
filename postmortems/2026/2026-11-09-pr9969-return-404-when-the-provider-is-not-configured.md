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
source: backfilled
---

# fix(web-search): return 404 when the provider is not configured

[#9969](https://github.com/macro-inc/macro/pull/9969), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

When `TAVILY_API_KEY` is unset, `crates/web_search` fails every call with `ProviderError::NotConfigured`, and the router returned 503 for it. In agent-harness-service, `POST /cognition/web/search` and `/cognition/web/fetch` therefore showed up as HTTP server errors and made up most of the errors behind the `trace.http.server.request.errors` anomaly monitor. A missing provider key means the feature is unavailable in this deployment. It is not a server failure.

## Fix

- `WebSearchError::NotConfigured` now maps to **404**. The body keeps the existing `web_search_not_configured` code, so callers can still tell this case apart. This follows the authentication service, where `MicrosoftAuthError::NotConfigured` maps to 404.
- The router logs the refusal at `warn` instead of `error`. The service span (`web.search` / `web.fetch`, `instrument(err)`) still records it as an error event, as it already does for every other refusal the routes answer with a 4xx. Startup still logs an error once when the key is missing (`TavilyClient::from_env`).
- Throttling stays 503 and provider failures stay 502.
- New router test: with an unconfigured provider, both routes return 404 and the stable error body.
- Regenerated the cognition OpenAPI spec, the web client, and the SDK types to document the 404. Updated `crates/web_search/AGENTS.md`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
