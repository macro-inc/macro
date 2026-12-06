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
source: enriched
---

# fix(image-proxy): sandbox proxied images

[#10433](https://github.com/macro-inc/macro/pull/10433), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The image proxy served upstream responses on its own origin without restricting them to accepted media types and without a sandbox policy.

## Fix

`image_proxy_service/src/api/proxy.rs` accepts the supported image media types and generic binary responses, and rejects other media types with 415. The proxy router applies `nosniff` and a sandboxing content security policy to its responses.

## How it was found

_not recorded_

## Prevention

`image_proxy_service/src/api/proxy/test.rs` and `src/api/test.rs` cover media type handling and the response headers.

## Prior art

None found.
