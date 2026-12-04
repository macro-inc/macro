---
pr: 1565
title: "fix-message-order"
date: 2026-02-18
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message.rs"
  - "rust/cloud-storage/stream/src/domain/ext.rs"
severity: user-facing
source: enriched
---

# fix-message-order

[#1565](https://github.com/macro-inc/macro/pull/1565), merged 2026-02-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Route response streaming and persistence through `stream_and_save_message` in `document_cognition_service/src/api/stream/chat_message.rs`. Remove the caller's oneshot and separate save task. Update `StreamRepoExt::from_async_stream` to stop returning a join handle.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
