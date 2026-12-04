---
pr: 3687
title: "fix: make image work"
date: 2026-06-01
area: "repo"
crates: []
paths:
  - ".env-local.enc"
  - "js/bun.lock"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/agent/Cargo.toml"
  - "rust/cloud-storage/agent/src/convert.rs"
  - "rust/cloud-storage/agent/src/convert/test.rs"
  - "rust/cloud-storage/attachment/src/image/base_64_image.rs"
  - "rust/cloud-storage/attachment/src/image/base_64_image/test.rs"
  - "rust/cloud-storage/attachment/src/image/mod.rs"
  - "rust/cloud-storage/documents/src/inbound/attachment/service.rs"
  - "rust/cloud-storage/macro_aws_config/src/lib.rs"
  - "rust/cloud-storage/macro_aws_config/src/test.rs"
severity: user-facing
source: enriched
---

# fix: make image work

[#3687](https://github.com/macro-inc/macro/pull/3687), merged 2026-06-01.

## Symptom

Image attachments could be omitted from agent input.

## Root cause

The agent's user message conversion did not append image attachment parts to the provider message.

## Fix

`agent/src/convert.rs` converts attachment parts into user content, including static image URLs and base64 WebP images. `attachment/src/image/base_64_image.rs` provides downscaled WebP image data.

## How it was found

_not recorded_

## Prevention

`agent/src/convert/test.rs` adds `user_message_with_image_url_attachment_includes_image_content` and `user_message_with_base64_image_is_sent_as_webp`.

## Prior art

None found.
