---
pr: 4871
title: "fix(calls): use cloudfront for calls"
date: 2026-07-15
area: "calls"
crates:
  - "call"
  - "document_storage_service"
paths:
  - "Cargo.lock"
  - "crates/call/Cargo.toml"
  - "crates/call/src/domain/ports.rs"
  - "crates/call/src/outbound/s3_recording_storage.rs"
  - "crates/call/src/outbound/s3_recording_storage/test.rs"
  - "crates/call/src/outbound/s3_recording_storage/test_private_key.pem"
  - "infra/stacks/call-recording/index.ts"
  - "infra/stacks/link-sharing/index.ts"
  - "infra/stacks/link-sharing/s3-cloudfront-distribution.ts"
  - "services/document_storage_service/src/config.rs"
  - "services/document_storage_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(calls): use cloudfront for calls

[#4871](https://github.com/macro-inc/macro/pull/4871), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Call recordings require us to serve the urls through cloudfront so we can get over the COEP error

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/call/src/outbound/s3_recording_storage/test_private_key.pem`

## Prior art

_not recorded_
