---
pr: 3860
title: "fix(calls): change the key used for call image preview generation"
date: 2026-06-09
area: "calls"
crates: []
paths:
  - "rust/cloud-storage/call/src/domain/ports.rs"
  - "rust/cloud-storage/call/src/domain/service.rs"
  - "rust/cloud-storage/call/src/domain/service/test.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo/test.rs"
  - "rust/cloud-storage/call/src/outbound/s3_recording_storage.rs"
  - "rust/cloud-storage/call_recording_preview_handler/src/db.rs"
  - "rust/cloud-storage/call_recording_preview_handler/src/key.rs"
  - "rust/cloud-storage/call_recording_preview_handler/src/key/test.rs"
severity: user-facing
source: enriched
---

# fix(calls): change the key used for call image preview generation

[#3860](https://github.com/macro-inc/macro/pull/3860), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

Call preview keys used the recording filename including `.mp4` as their directory name.

## Fix

`call_recording_preview_handler/src/key.rs` derives the preview directory from the recording stem. The call service tries both stem and legacy filename paths when no preview key is stored.

## How it was found

_not recorded_

## Prevention

`call/src/domain/service/test.rs` covers stem derivation and legacy fallback, and `call_recording_preview_handler/src/key/test.rs` covers nested paths and dotted filenames.

## Prior art

None found.
