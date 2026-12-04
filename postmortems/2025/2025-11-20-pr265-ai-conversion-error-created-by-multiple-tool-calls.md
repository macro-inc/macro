---
pr: 265
title: "fix (ai): conversion error created by multiple tool calls"
date: 2025-11-20
area: "unknown"
crates: []
paths:
  - ".DS_Store"
  - "rust/cloud-storage/ai/src/types/providers/openai/message.rs"
  - "rust/cloud-storage/ai/src/types/providers/openai/mod.rs"
  - "rust/cloud-storage/ai/src/types/providers/openai/response.rs"
severity: user-facing
source: enriched
---

# fix (ai): conversion error created by multiple tool calls

[#265](https://github.com/macro-inc/macro/pull/265), merged 2025-11-20.

## Symptom

Chat request conversion could fail when an assistant turn contained multiple tool calls.

## Root cause

The `ChatMessage` conversion in `rust/cloud-storage/ai/src/types/providers/openai/message.rs` accumulated assistant text separately from tool calls. The request conversion then relied on `order_messages_tool_calls` to reorder the converted messages.

## Fix

The message conversion buffers assistant text and tool calls and emits them together in an assistant request message. The conversion in `rust/cloud-storage/ai/src/types/providers/openai/response.rs` uses the resulting order directly.

## How it was found

_not recorded_

## Prevention

The diff removes `test_order_correction` from `rust/cloud-storage/ai/src/types/providers/openai/mod.rs`. No new regression test added.

## Prior art

None found.
