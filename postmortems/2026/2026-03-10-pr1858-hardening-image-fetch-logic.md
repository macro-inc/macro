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
source: enriched
---

# fix(image_proxy_service): Hardening image fetch logic

[#1858](https://github.com/macro-inc/macro/pull/1858), merged 2026-03-10.

## Symptom

_not recorded_

## Root cause

The image proxy used string-prefix URL checks and relied on the response's declared length for its size cap.

## Fix

`image_proxy_service/src/api/proxy/mod.rs` parses HTTP and HTTPS URLs, checks resolved destination addresses, and caps bytes as the upstream response streams in. `src/main.rs` configures an upstream request timeout.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/image_proxy_service/src/api/proxy/test.rs` covers accepted URL schemes, malformed URLs, fragment stripping, and internal-address classification.

## Prior art

None found.
