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
source: enriched
---

# fix(chat): keep the AI from surfacing or reading its own running chat

[#4963](https://github.com/macro-inc/macro/pull/4963), merged 2026-07-17.

## Symptom

The AI agent could list or read the conversation it was currently running in.

## Root cause

The soup and chat tool contexts did not carry the running chat ID, leaving the list and read handlers without a way to exclude it.

## Fix

Populate `self_chat_id` per request in `ai_tools/src/tool_context.rs`. Filter the chat out of `ListEntities` and reject direct reads in `read_chat.rs`.

## How it was found

_not recorded_

## Prevention

Add self-chat coverage in `crates/chat/src/inbound/toolset/test.rs` and `crates/soup/src/inbound/toolset/test.rs`.

## Prior art

None found.
