---
pr: 13115
title: "fix(search): stop failing a search whose filters leave no chats"
date: 2026-12-02
area: "search"
crates:
  - "search_service"
paths:
  - "crates/search_service/src/api/search/simple/simple_chat.rs"
  - "crates/search_service/src/api/search/simple/simple_chat/test.rs"
severity: user-facing
source: enriched
---

# fix(search): stop failing a search whose filters leave no chats

[#13115](https://github.com/macro-inc/macro/pull/13115), merged 2026-12-02.

## Symptom

Unified search returned HTTP 500 when a folder or owner filter left no matching chats.

## Root cause

`simple_chat::search_names` passed an empty list to the name index in IDs-only mode, which rejected it.

## Fix

Return empty hits with a completed cursor in `simple_chat.rs` when the filter yields no chat IDs. Other result sources can still contribute to unified search.

## How it was found

The regression test reproduced `NameSearch(EmptyIdsWithIdsOnly)` before the fix.

## Prevention

`simple_chat/test.rs` checks that an empty IDs-only scope matches no names.

## Prior art

None found.
