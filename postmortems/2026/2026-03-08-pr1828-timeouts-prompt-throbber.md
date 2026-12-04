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
source: backfilled
---

# fix(ai): timeouts, prompt, throbber

[#1828](https://github.com/macro-inc/macro/pull/1828), merged 2026-03-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Timeout based on token timer 
- Improve prompt for code execution / DSS tools
- Fix throbber not showing for tool calls

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
