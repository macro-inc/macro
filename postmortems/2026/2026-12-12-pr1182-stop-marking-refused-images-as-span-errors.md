---
pr: 1182
title: "fix(image-proxy): stop marking refused images as span errors"
date: 2026-12-12
area: "image-proxy"
crates:
  - "image_proxy_service"
paths:
  - "services/image_proxy_service/src/api/proxy.rs"
  - "services/image_proxy_service/src/api/proxy/test.rs"
  - "services/image_proxy_service/src/api/test.rs"
severity: internal
source: written
---

# fix(image-proxy): stop marking refused images as span errors

[#1182](https://github.com/macro-inc/macro-internal/pull/1182).

## Symptom

"Internal span errors abnormally high" fired for image-proxy-service: about
31,000 error spans in 12 hours.

## Root cause

An upstream 4xx (here, images of a private repository returning 404) set the
handler span's error status, and the 4xx response had no Cache-Control, so a
client re-fetched it on every render.

## Fix

Refusals the URL or its host causes record an `outcome` on the span instead of
an error status, client-error refusals carry `Cache-Control: private,
max-age=600`, and the caller's id is no longer recorded on the span.

## How it was found

The alert, then the service's error spans grouped by client and upstream URL.

## Prevention

A unit test pins the Cache-Control split; the contract tests pin the error
responses' headers.

## Prior art

None found.
