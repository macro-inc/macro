---
pr: 1828
title: "fix(ai): timeouts, prompt, throbber"
date: 2026-03-08
area: "ai"
crates: []
paths:
  - ".claude/skills/debug-service/SKILL.md"
  - "js/app/packages/core/component/AI/component/message/ChatMessages.tsx"
  - "rust/cloud-storage/ai/src/prompts/mod.rs"
  - "rust/cloud-storage/ai/src/tool/tool_loop/cli.rs"
  - "rust/cloud-storage/ai_tools/src/prompts/all_tools.md"
  - "rust/cloud-storage/document_cognition_service/src/api/stream/chat_message.rs"
severity: user-facing
source: enriched
---

# fix(ai): timeouts, prompt, throbber

[#1828](https://github.com/macro-inc/macro/pull/1828), merged 2026-03-08.

## Symptom

Chat did not consistently display its activity indicator during tool calls.

## Root cause

`ChatMessages.tsx` split the indicator across generation and tool-response checks. `stream_and_save_message` also awaited the next model response without a token-idle deadline.

## Fix

`ChatMessages` uses one indicator condition for an active or awaited stream. `chat_message.rs` yields an internal stream error after three minutes without a token. `all_tools.md` clarifies when to execute code and when to create a workspace document.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
