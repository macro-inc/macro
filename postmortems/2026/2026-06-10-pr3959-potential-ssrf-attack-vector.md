---
pr: 3959
title: "fix(image_proxy_service): potential ssrf attack vector"
date: 2026-06-10
area: "image_proxy_service"
crates: []
paths:
  - "rust/cloud-storage/image_proxy_service/src/api/mod.rs"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/mod.rs"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/resolver.rs"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs"
  - "rust/cloud-storage/image_proxy_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(image_proxy_service): potential ssrf attack vector

[#3959](https://github.com/macro-inc/macro/pull/3959), merged 2026-06-10.

## Symptom

The image proxy had a potential server-side request forgery exposure.

## Root cause

The image fetch client relied on automatic redirects without enforcing destination checks at each hop.

## Fix

`image_proxy_service/src/api/proxy/mod.rs` disables automatic redirects, validates upstream destinations and redirects, and uses `PrivateIpFilteringResolver` for DNS resolution. The proxy keeps a bounded redirect limit and request timeouts.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs` adds coverage for the proxy destination-validation rules.

## Prior art

- [#1858](https://github.com/macro-inc/macro/pull/1858): Earlier hardening of the same image fetch path.
