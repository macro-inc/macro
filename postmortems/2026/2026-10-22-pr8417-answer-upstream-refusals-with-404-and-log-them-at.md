---
pr: 8417
title: "fix(image-proxy): answer upstream refusals with 404 and log them at WARN"
date: 2026-10-22
area: "image-proxy"
crates:
  - "image_proxy_service"
paths:
  - "services/image_proxy_service/src/api/proxy.rs"
  - "services/image_proxy_service/src/api/proxy/test.rs"
severity: user-facing
source: backfilled
---

# fix(image-proxy): answer upstream refusals with 404 and log them at WARN

[#8417](https://github.com/macro-inc/macro/pull/8417), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The image proxy fetches arbitrary third-party URLs out of email HTML. Hosts that refuse hotlinking, rate limit us, or have dropped the image are routine, but each refusal logs at ERROR twice: once from `#[instrument(err(Debug))]` on `proxy_request_handler` (`proxy.rs:163`), and again from tower-http's `on_failure` ("response failed"), because the proxy answers an upstream 4xx with 502.

Datadog, 7 days to 2026-10-21, `service:image-proxy-service status:error` ([logs](https://us5.datadoghq.com/logs?query=service%3Aimage-proxy-service%20status%3Aerror&from_ts=1791934200000&to_ts=1792539000000&live=false)). Almost all of it comes from `cloud-storage-cluster-prod`.

| Handler span error | Count |
| --- | --- |
| `UpstreamStatus(403)` | 2,201 |
| `UpstreamStatus(429)` | 94 |
| `UpstreamStatus(402)` | 67 |
| `UpstreamStatus(401)` / `(404)` / `(400)` | 21 / 15 / 2 |
| `NotAnImage(..)` | ~80 |
| `DnsLookupFailed`, redirect limit, timeouts, network | ~85 |
| `UpstreamStatus(5xx)`, `ImageTooLarge` | 10 |

tower-http also logged "response failed" 2,463 times in the same window, mostly for the same upstream 4xx requests. These started around 10-14 20:50Z.

Why these are expected: a 403, 429, 402, or 404 from a third-party host is that host's decision, and nothing on our side can fix it. The web client (`apps/web/src/features/email-message/image-adapter.ts`) only checks `response.ok`, so answering 404 instead of 502 changes nothing for users.

## Fix

- `IntoResponse for ProxyError`: an upstream 4xx now answers 404, and an upstream 5xx still answers 502. tower-http therefore stops logging refusals as server failures, but still logs upstream 5xx and timeouts.
- `proxy_request_handler` now logs at WARN (`err(level = Level::WARN, Debug)`). Every `ProxyError` except `ResponseBuild` is caused by the URL or its host. `ResponseBuild` is our own failure and still logs at ERROR where it happens.
- Tests cover the status mapping for upstream 4xx and 5xx.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
