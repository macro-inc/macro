---
pr: 2679
title: "fix(unfurl): Improvements to unfurl service to have it match what we do for similar functionality in other services"
date: 2026-04-20
area: "unfurl"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/unfurl_service/Cargo.toml"
  - "rust/cloud-storage/unfurl_service/src/api/context.rs"
  - "rust/cloud-storage/unfurl_service/src/api/mod.rs"
  - "rust/cloud-storage/unfurl_service/src/api/proxy/mod.rs"
  - "rust/cloud-storage/unfurl_service/src/api/unfurl/get_unfurl.rs"
  - "rust/cloud-storage/unfurl_service/src/api/unfurl/mod.rs"
  - "rust/cloud-storage/unfurl_service/src/http_safety/mod.rs"
  - "rust/cloud-storage/unfurl_service/src/http_safety/test.rs"
  - "rust/cloud-storage/unfurl_service/src/lib.rs"
  - "rust/cloud-storage/unfurl_service/src/main.rs"
  - "rust/cloud-storage/unfurl_service/src/openapi.rs"
  - "rust/cloud-storage/unfurl_service/src/unfurl/mod.rs"
severity: user-facing
source: enriched
---

# fix(unfurl): Improvements to unfurl service to have it match what we do for similar functionality in other services

[#2679](https://github.com/macro-inc/macro/pull/2679), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

The unfurl and proxy routes lacked shared request handling through the service's HTTP client and safety checks.

## Fix

Pass a shared HTTP client through `ApiContext` in `unfurl_service/src/api/context.rs`. Apply shared outbound request safety and response size limits to unfurl and proxy requests, and centralize error handling under `http_safety`.

## How it was found

_not recorded_

## Prevention

Add request safety tests in `unfurl_service/src/http_safety/test.rs` and update router tests to supply `ApiContext` in `unfurl_service/src/api/mod.rs`.

## Prior art

None found.
