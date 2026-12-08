---
pr: 2636
title: "fix(sfs): image downscaling"
date: 2026-04-17
area: "sfs"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/Cargo.toml"
  - "rust/cloud-storage/ai/Cargo.toml"
  - "rust/cloud-storage/static_file_service/Cargo.toml"
  - "rust/cloud-storage/static_file_service/src/api/event/poll.rs"
  - "rust/cloud-storage/static_file_service/src/api/event/s3_create.rs"
  - "rust/cloud-storage/static_file_service/src/api/event/s3_message.rs"
  - "rust/cloud-storage/static_file_service/src/service/image.rs"
  - "rust/cloud-storage/static_file_service/src/service/image/test.rs"
  - "rust/cloud-storage/static_file_service/src/service/mod.rs"
  - "rust/cloud-storage/static_file_service/src/service/s3/client.rs"
severity: user-facing
source: enriched
---

# fix(sfs): image downscaling

[#2636](https://github.com/macro-inc/macro/pull/2636), merged 2026-04-17.

## Symptom

Large static image uploads retained their original dimensions.

## Root cause

`handle_s3_create` in `static_file_service/src/api/event/s3_create.rs` only marked uploads complete.

## Fix

Pass the storage client into the create-event handler and attempt to downscale supported images before marking them uploaded. Resize images beyond 1080 pixels on their longest side in `service/image.rs`, preserving aspect ratio, and write back the replacement bytes.

## How it was found

_not recorded_

## Prevention

`static_file_service/src/service/image/test.rs` covers JPEG and PNG resizing, aspect ratio, size limits, boundary behavior, and content-type mapping.

## Prior art

None found.
