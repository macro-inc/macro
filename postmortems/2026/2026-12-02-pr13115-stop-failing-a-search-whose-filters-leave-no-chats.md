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
source: backfilled
---

# fix(search): stop failing a search whose filters leave no chats

[#13115](https://github.com/macro-inc/macro/pull/13115), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A search whose chat filter narrows the chats to none answered 500 "unable to name search". Two filters do that: a folder with no chats (Drive's search inside a folder), and a chat owner filter for someone who owns no chats (the Agents list's Owned and Running tabs). The chat name search was handed an empty id list in ids-only mode, which `name_search::search_chat_names` refuses, and that error failed the whole unified search. `simple_chat::search_names` now matches no chat names for that set, as the content search already does by leaving the chats index out. The new test fails on main with `NameSearch(EmptyIdsWithIdsOnly)`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
