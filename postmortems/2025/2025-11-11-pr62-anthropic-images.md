---
pr: 62
title: "fix(ai): anthropic images"
date: 2025-11-11
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/.gitignore"
  - "rust/cloud-storage/ai/src/types/request_builder.rs"
  - "rust/cloud-storage/anthropic/src/client/mod.rs"
  - "rust/cloud-storage/anthropic/src/openai/request/conversions.rs"
  - "rust/cloud-storage/anthropic/src/openai/stream_response.rs"
  - "rust/cloud-storage/anthropic/src/types/request.rs"
  - "rust/cloud-storage/document_cognition_service/justfile"
  - "rust/cloud-storage/document_cognition_service/src/api/ws/chat_message/attachment.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/ws/chat_message/mod.rs"
severity: user-facing
source: enriched
---

# fix(ai): anthropic images

[#62](https://github.com/macro-inc/macro/pull/62), merged 2025-11-11.

## Symptom

Image inputs produced malformed messages for the Anthropic API.

## Root cause

The conversion in `anthropic/src/openai/request/conversions.rs` emitted URL and base64 values as top-level content kinds and passed the full data URI into the base64 data field.

## Fix

In `anthropic/src/types/request.rs`, `RequestContentKind::Image` wraps a typed `ImageSource`. The conversion now wraps both kinds of image sources and strips the data URI prefix from inline base64 data.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
