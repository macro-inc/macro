---
pr: 11443
title: "fix(search): remove a call or chat from search when its event finds it gone"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/process.rs"
  - "services/search_processing_service/src/process/call.rs"
  - "services/search_processing_service/src/process/call/test.rs"
  - "services/search_processing_service/src/process/chat.rs"
  - "services/search_processing_service/src/process/chat/test.rs"
  - "services/search_processing_service/src/process/test_support.rs"
severity: user-facing
source: backfilled
---

# fix(search): remove a call or chat from search when its event finds it gone

[#11443](https://github.com/macro-inc/macro/pull/11443), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When a call or chat message event found its source row missing, the handler returned success and left whatever search held, so a call or chat removed without its own delete reaching the indexer stayed searchable. Now a call event whose call row is gone deletes the call's documents, and a chat message event whose message row is gone deletes that message, and the whole chat when the chat row is gone too; a trashed chat keeps its other messages, since search keeps trashed chats until they are permanently deleted. The chat check reuses the existing chat history query, which returns trashed chats, and runs only when a message row is missing; a database error still fails the event.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/search_processing_service/src/process/test_support.rs`

## Prior art

_not recorded_
