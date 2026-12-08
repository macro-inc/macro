---
pr: 4416
title: "fix(image-proxy): send browser User-Agent with no-UA fallback retry"
date: 2026-06-30
area: "image-proxy"
crates: []
paths:
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/mod.rs"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs"
severity: user-facing
source: enriched
---

# fix(image-proxy): send browser User-Agent with no-UA fallback retry

[#4416](https://github.com/macro-inc/macro/pull/4416), merged 2026-06-30.

## Symptom

Some images displayed as broken in email when fetched through the image proxy.

## Root cause

The upstream request in `image_proxy_service/src/api/proxy/mod.rs` lacked a User-Agent. Some image origins returned HTTP 403 to those requests.

## Fix

Send a browser-compatible User-Agent on the first upstream request. Retry once without that header for an upstream HTTP status error or non-image response.

## How it was found

Requests to affected origins returned HTTP 403 without a User-Agent and succeeded when a header was supplied.

## Prevention

`test_is_retryable_without_ua` in `image_proxy_service/src/api/proxy/test.rs` verifies which upstream errors permit the fallback.

## Prior art

None found.
