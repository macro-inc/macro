---
pr: 4963
title: "fix(chat): keep the AI from surfacing or reading its own running chat"
date: 2026-07-17
area: "chat"
crates:
  - "ai_tools"
  - "chat"
  - "soup"
paths:
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/chat/src/inbound/toolset/mod.rs"
  - "crates/chat/src/inbound/toolset/read_chat.rs"
  - "crates/chat/src/inbound/toolset/test.rs"
  - "crates/soup/src/inbound/toolset/list_entities.rs"
  - "crates/soup/src/inbound/toolset/mod.rs"
  - "crates/soup/src/inbound/toolset/test.rs"
severity: user-facing
source: backfilled
---

# fix(chat): keep the AI from surfacing or reading its own running chat

[#4963](https://github.com/macro-inc/macro/pull/4963), merged 2026-07-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

ListEntities and ReadChat now exclude/refuse the chat the AI agent is currently running in, so it can no longer see or read its own conversation via soup, search, or the read tool (macro-2457).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
