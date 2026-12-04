---
pr: 11440
title: "fix(search): delete the messages and segments of a deleted chat or call"
date: 2026-11-19
area: "search"
crates:
  - "opensearch_client"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/delete/by_query.rs"
  - "crates/opensearch_client/src/delete/by_query/test.rs"
  - "crates/opensearch_client/src/delete/call_record.rs"
  - "crates/opensearch_client/src/delete/call_record/test.rs"
  - "crates/opensearch_client/src/delete/chat.rs"
  - "crates/opensearch_client/src/delete/chat/test.rs"
  - "crates/opensearch_client/src/delete/mod.rs"
  - "crates/opensearch_client/src/test_support.rs"
  - "crates/opensearch_client/src/upsert/call_record.rs"
  - "crates/opensearch_client/src/upsert/chat_message.rs"
severity: user-facing
source: backfilled
---

# fix(search): delete the messages and segments of a deleted chat or call

[#11440](https://github.com/macro-inc/macro/pull/11440), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Chat message and call segment documents store their own id in `entity_id` and carry no `channel_id`; only their join field (`chat_relation`, `call_relation`) names the chat or call they belong to. The deletes matched on the parent's fields instead:

- deleting a chat or a call matched `entity_id` = its id, which removed the parent and left every message or segment;
- deleting a channel's calls matched `channel_id`, which removed the calls and left their segments;
- deleting one chat message matched the chat's id together with `chat_message_id` on the same document, which no document has, so it removed nothing;
- deleting a user's chats matched `user_id`, which only the chats carry, so their messages stayed.

On a local OpenSearch with the indices `create_indices.ts` creates, each of these left the children in place. Children of a deleted chat or call are not returned by search, because every chat and call query requires the parent document. A message deleted from a chat that still exists is: chat search matches the chat through its messages' content.

## Fix

- `delete_chat_by_id` and `delete_call_record_by_id` also match `parent_id` for the child relation, so the parent and its children go in one delete-by-query.
- `delete_call_records_by_channel_id` and `delete_chat_by_user_id` also match the children of the calls in the channel and of the user's chats (`has_parent` on the parent's `channel_id` or `user_id`).
- `delete_chat_message_by_id` deletes the message's document by its id, `{chat_id}:{chat_message_id}`.
- The two `has_parent` deletes remove the children first, then the parents, so a delete that stops partway leaves parents a retry can still find their children by. Every chat and call delete goes through `delete/by_query.rs`, which refreshes the index first, so the delete also reaches children written a moment before it, and fails on an error status, per-document failures, a timeout or a cancellation instead of reading a partial delete as done.
- Ignored tests in `delete/chat/test.rs` and `delete/call_record/test.rs` index chats and calls into a scratch copy of the live `chats` and `call_records` mappings and run each delete; they fail on main and pass here. `test_support` gains the scratch-index helpers.
- `AGENTS.md` gotcha: reach a chat's or call's children through the join field.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/src/test_support.rs`

## Prior art

_not recorded_
