---
pr: 3672
title: "fix (ai): scheduled agent goofy rendering"
date: 2026-06-01
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/agent/src/accumulator.rs"
  - "rust/cloud-storage/agent/src/accumulator/test.rs"
  - "rust/cloud-storage/agent/src/lib.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message/mod.rs"
  - "rust/cloud-storage/document_cognition_service/src/api/structured_completion.rs"
  - "rust/cloud-storage/scheduled_action/src/outbound/inprocess_executor/agent_task.rs"
severity: user-facing
source: enriched
---

# fix (ai): scheduled agent goofy rendering

[#3672](https://github.com/macro-inc/macro/pull/3672), merged 2026-06-01.

## Symptom

Scheduled agent output rendered incorrectly.

## Root cause

_not recorded_

## Fix

The agent crate adds `StreamAccumulator` and uses it in scheduled execution, chat streaming, and structured completion. It merges consecutive text or thinking parts for storage and returns unmerged deltas for forwarding.

## How it was found

_not recorded_

## Prevention

`agent/src/accumulator/test.rs` covers consecutive merging, tool-call boundaries, distinct part types, and forwarding unmerged deltas.

## Prior art

- [#3564](https://github.com/macro-inc/macro/pull/3564): Addressed merging consecutive deltas before this logic was shared.
