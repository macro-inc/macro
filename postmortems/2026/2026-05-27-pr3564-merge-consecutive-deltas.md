---
pr: 3564
title: "fix(ai): merge consecutive deltas"
date: 2026-05-27
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/agent/src/agent_loop.rs"
  - "rust/cloud-storage/agent/src/convert.rs"
  - "rust/cloud-storage/agent/src/convert/test.rs"
  - "rust/cloud-storage/agent/src/lib.rs"
  - "rust/cloud-storage/document_cognition_service/agent_input.log"
  - "rust/cloud-storage/document_cognition_service/agent_output.log"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message/test.rs"
severity: user-facing
source: enriched
---

# fix(ai): merge consecutive deltas

[#3564](https://github.com/macro-inc/macro/pull/3564), merged 2026-05-27.

## Symptom

Adjacent text or thinking deltas were retained as separate parts in the saved chat response.

## Root cause

_not recorded_

## Fix

`agent/src/convert.rs` adds `merge_consecutive_parts` to combine adjacent text or adjacent thinking while preserving boundaries between different part types. The change includes the streamed chat message persistence path.

## How it was found

_not recorded_

## Prevention

`agent/src/convert/test.rs` covers coalescing and empty input. `document_cognition_service/src/api/stream/chat_message/test.rs` adds stream persistence coverage.

## Prior art

None found.
