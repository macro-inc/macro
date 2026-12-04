---
pr: 3091
title: "fix(ai): token loss on error + error type"
date: 2026-05-06
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message.rs"
severity: user-facing
source: enriched
---

# fix(ai): token loss on error + error type

[#3091](https://github.com/macro-inc/macro/pull/3091), merged 2026-05-06.

## Symptom

A failed chat stream could lose content that had already appeared in the UI and emit an error outside the expected stream event shape.

## Root cause

`stream_and_save_message` in `chat_message.rs` serialized the bare error and did not consistently persist the parts it had actually yielded.

## Fix

`stream_and_save_message` serializes failures as `ChatStream::Error`. It builds the saved response from the parts yielded to the durable stream, preserving the partial output already shown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2069](https://github.com/macro-inc/macro/pull/2069): Earlier fix to save partial responses after a stream error.
