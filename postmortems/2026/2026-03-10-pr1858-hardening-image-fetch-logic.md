---
pr: 1858
title: "fix(image_proxy_service): Hardening image fetch logic"
date: 2026-03-10
area: "image_proxy_service"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/image_proxy_service/Cargo.toml"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/mod.rs"
  - "rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs"
  - "rust/cloud-storage/image_proxy_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(image_proxy_service): Hardening image fetch logic

[#1858](https://github.com/macro-inc/macro/pull/1858), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hardens the image proxy endpoint against security and reliability issues.

## How it was found

_not recorded_

## Prevention

- URL validation (scheme enforcement, fragment stripping, invalid input)
- `is_private_ip` coverage for loopback, private ranges, link-local, unspecified, broadcast, IPv6-mapped IPv4, and public IPs
- `assert_not_internal` integration tests for loopback, AWS metadata endpoint, and public domains

## Prior art

_not recorded_
