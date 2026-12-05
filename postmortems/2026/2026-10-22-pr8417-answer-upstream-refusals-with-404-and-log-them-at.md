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
source: enriched
---

# fix(image-proxy): answer upstream refusals with 404 and log them at WARN

[#8417](https://github.com/macro-inc/macro/pull/8417), merged 2026-10-22.

## Symptom

Routine upstream image refusals returned HTTP 502 and generated duplicate error logs.

## Root cause

The image proxy mapped upstream 4xx responses to a gateway error, causing both the handler span and HTTP failure logging to emit errors.

## Fix

In `proxy.rs`, map upstream client errors to HTTP 404 and log handler errors at warning level. Keep Bad Gateway for upstream server errors.

## How it was found

Production logs showed frequent upstream refusal statuses, with 403 by far the most common.

## Prevention

`services/image_proxy_service/src/api/proxy/test.rs` adds `test_upstream_refusals_are_not_found` and `test_upstream_server_errors_are_bad_gateway`.

## Prior art

None found.
