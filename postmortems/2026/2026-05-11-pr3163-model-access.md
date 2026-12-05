---
pr: 3163
title: "fix model access"
date: 2026-05-11
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message.rs"
severity: user-facing
source: enriched
---

# fix model access

[#3163](https://github.com/macro-inc/macro/pull/3163), merged 2026-05-11.

## Symptom

Chat streaming used the hardcoded model instead of the caller-selected model.

## Root cause

`stream_and_save_message` shadowed its model argument with `Model::Claude45Haiku`.

## Fix

`rust/cloud-storage/document_cognition_service/src/api/stream/chat_message.rs` removes the local model assignment. The stream uses the model passed to the function.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
