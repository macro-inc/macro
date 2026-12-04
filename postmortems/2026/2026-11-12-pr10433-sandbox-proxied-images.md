---
pr: 10433
title: "fix(image-proxy): sandbox proxied images"
date: 2026-11-12
area: "image-proxy"
crates:
  - "image_proxy_service"
paths:
  - "services/image_proxy_service/AGENTS.md"
  - "services/image_proxy_service/src/api/proxy.rs"
  - "services/image_proxy_service/src/api/proxy/test.rs"
  - "services/image_proxy_service/src/api/test.rs"
severity: user-facing
source: backfilled
---

# fix(image-proxy): sandbox proxied images

[#10433](https://github.com/macro-inc/macro/pull/10433), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The image proxy re-serves upstream images from its own origin. Some image types, such as SVG, are documents that a browser can execute when the proxied URL is opened directly. Connector logos rely on SVG through the proxy, so SVG must keep working while no proxied response can run script or be content-sniffed on this origin.

## Fix

- Accept image media types and their common aliases (raster formats plus `image/svg+xml`) and `application/octet-stream`, which many image hosts send or which applies when no `Content-Type` is present. Other types, such as `text/html`, are refused with 415.
- One response layer on the proxy router adds `X-Content-Type-Options: nosniff` and `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; sandbox` to every `/proxy` response, including errors and unmatched paths. Neither affects `` rendering.
- SVG responses also carry `Content-Disposition: attachment`, for clients that ignore the CSP sandbox; `` ignores it.
- Rename `ProxyError::NotAnImage` to `UnsupportedMediaType`, and record the header rule in the service `AGENTS.md`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
