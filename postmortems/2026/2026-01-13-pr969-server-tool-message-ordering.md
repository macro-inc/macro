---
pr: 969
title: "fix(ai): server-tool message ordering"
date: 2026-01-13
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/Link.tsx"
  - "rust/cloud-storage/ai/src/tool/tool_loop/chat.rs"
severity: user-facing
source: enriched
---

# fix(ai): server-tool message ordering

[#969](https://github.com/macro-inc/macro/pull/969), merged 2026-01-13.

## Symptom

Server-side tool messages could appear out of order in the chat history passed to the model.

## Root cause

In `ai/src/tool/tool_loop/chat.rs`, assistant text, tool calls, and tool responses were accumulated separately across the stream.

## Fix

Build an ordered message vector in `chat.rs` using assistant segments and their pending tool messages. Default web search result links to collapsed in `Link.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
