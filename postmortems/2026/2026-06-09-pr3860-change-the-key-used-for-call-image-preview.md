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
source: backfilled
---

# fix(calls): change the key used for call image preview generation

[#3860](https://github.com/macro-inc/macro/pull/3860), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`/calls/{channel_id}/{date}.mp4/PREVIEW.jpg` -> `/calls/{channel_id}/{date}/PREVIEW.jpg`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
