---
pr: 2671
title: "fix(ai): tool error handling"
date: 2026-04-20
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai/src/tool/tool_loop/chat/agent.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/chat/test.rs"
  - "rust/cloud-storage/ai/src/types/providers/openai/message.rs"
severity: user-facing
source: enriched
---

# fix(ai): tool error handling

[#2671](https://github.com/macro-inc/macro/pull/2671), merged 2026-04-20.

## Symptom

_not recorded_

## Root cause

`chat/agent.rs` and the OpenAI message converter used separate paths to represent tool failures.

## Fix

The agent records tool execution failures while assembling tool responses and conversation messages. `openai/message.rs` uses the error description in the converted tool message.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/ai/src/tool/tool_loop/chat/test.rs` updates the tool failure expectation.

## Prior art

None found.
