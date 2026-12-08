---
pr: 3488
title: "fix(search): index persistent chats so agent chat content is searchable"
date: 2026-05-22
area: "search"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-92e2916a16d165600f457c778ac3db9ae11c6625c948798e19ca19da4a30f3c1.json"
  - "rust/cloud-storage/macro_db_client/fixtures/chat_message_info.sql"
  - "rust/cloud-storage/macro_db_client/src/chat/get.rs"
  - "rust/cloud-storage/macro_db_client/src/chat/get/test.rs"
severity: user-facing
source: enriched
---

# fix(search): index persistent chats so agent chat content is searchable

[#3488](https://github.com/macro-inc/macro/pull/3488), merged 2026-05-22.

## Symptom

Agent chat messages were missing from content search.

## Root cause

`get_chat_message_info` in `macro_db_client/src/chat/get.rs` filtered out persistent chats, and the cognition service created agent chats as persistent.

## Fix

`get_chat_message_info` removes the persistence condition from the message lookup. Search processing can now retrieve messages for both kinds of chats.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/macro_db_client/src/chat/get/test.rs` adds `persistent_chat_messages_are_indexed_for_search` using persistent and ephemeral records from `rust/cloud-storage/macro_db_client/fixtures/chat_message_info.sql`.

## Prior art

None found.
