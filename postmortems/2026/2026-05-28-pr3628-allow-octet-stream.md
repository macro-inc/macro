---
pr: 3628
title: "fix(image_proxy): allow octet stream"
date: 2026-05-28
area: "image_proxy"
crates: []
paths:
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/mod.rs"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs"
severity: user-facing
source: enriched
---

# fix(image_proxy): allow octet stream

[#3628](https://github.com/macro-inc/macro/pull/3628), merged 2026-05-28.

## Symptom

The image proxy rejected upstream image responses served as `application/octet-stream`.

## Root cause

`extract_content_type` in `image_proxy_service/src/api/proxy/mod.rs` accepted only types beginning with `image/`.

## Fix

The proxy extracts the media type without parameters and accepts images and generic binary responses. Other media types still return an unsupported content-type error.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs` checks image and octet-stream media types with and without parameters, plus rejected types.

## Prior art

- [#1858](https://github.com/macro-inc/macro/pull/1858): previously hardened this image fetch path.
