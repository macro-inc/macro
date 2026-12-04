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
source: enriched
---

# fix(calls): use cloudfront for calls

[#4871](https://github.com/macro-inc/macro/pull/4871), merged 2026-07-15.

## Symptom

Call recordings hit a cross-origin embedder policy error when loaded.

## Root cause

`crates/call/src/outbound/s3_recording_storage.rs` returned URLs signed for the storage bucket instead of the recording distribution.

## Fix

`S3RecordingStorage` signs recording and preview URLs for CloudFront. `infra/stacks/call-recording/index.ts` supplies the recording bucket origin and authorizes distribution reads.

## How it was found

_not recorded_

## Prevention

`crates/call/src/outbound/s3_recording_storage/test.rs` covers signature parameters, recording and preview prefixes, URL encoding, and malformed distribution URLs.

## Prior art

None found.
