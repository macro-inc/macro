---
pr: 11488
title: "fix(search): remove deleted chat messages that stay searchable"
date: 2026-11-19
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - ".sqlx/query-6e45d4a766cf63f6c72ea619d8aa26ca427d64c39fbd7412599ea8a224c513f2.json"
  - ".sqlx/query-b4a9b654af92e64f9dc1fef99d026ac800dfa6f88b854ccca1376bce8d476c8a.json"
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/chat.rs"
  - "crates/opensearch_client/src/chat_message_repair.rs"
  - "crates/opensearch_client/src/chat_message_repair/test.rs"
  - "crates/opensearch_client/src/error.rs"
  - "crates/opensearch_client/src/lib.rs"
  - "crates/opensearch_client/src/upsert.rs"
  - "services/search_processing_service/AGENTS.md"
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/api/context.rs"
  - "services/search_processing_service/src/api/internal/backfill.rs"
  - "services/search_processing_service/src/domain/chat_message_repair.rs"
  - "services/search_processing_service/src/domain/chat_message_repair/test.rs"
  - "services/search_processing_service/src/domain/email_attachment_status.rs"
  - "services/search_processing_service/src/domain/mod.rs"
  - "services/search_processing_service/src/main.rs"
  - "services/search_processing_service/src/outbound/chat_message_repair.rs"
  - "services/search_processing_service/src/outbound/chat_message_repair/test.rs"
  - "services/search_processing_service/src/outbound/mod.rs"
severity: user-facing
source: backfilled
---

# fix(search): remove deleted chat messages that stay searchable

[#11488](https://github.com/macro-inc/macro/pull/11488), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

Until #11440, deleting one message from a chat removed nothing from search: the single-message delete matched a field no document has. Every message deleted that way is still indexed as a child of its chat, and chat search matches a chat through its children's content, so a chat still turns up for words only a deleted message held. A backfill only writes, so it cannot remove them.

## Fix

- `POST /internal/backfill/deleted-chat-messages` starts a job that walks the `chats` index's message documents in message id order (`search_after` on `entity_id`), looks up each page's `ChatMessage` rows, and deletes the documents whose row is gone. Message rows are deleted outright, so a missing row is a deleted message. Messages of a chat whose row is gone too go the same way; that chat's own document stays, and search already drops it, since its row is gone.
- It is a dry run unless the body says `"dry_run": false`, resumes included: it reads and counts, and deletes nothing. The job record's entity is `deleted-chat-messages-dry-run` or `deleted-chat-messages`. The job status reports `enqueued` (messages read), `missing` (messages whose row is gone, what a run deletes), `updated` (deleted) and `cursor`; a stopped job's `error` says how many deletes failed. Each page's `search.deleted_chat_messages.page` span also records `gone_with_chat` and `gone_sample` (up to 10 gone messages as `chat_id:message_id`), so a dry run's finds can be checked against `ChatMessage` before a real run.
- Database access is read-only: two primary-key lookups per page. The page is looked up on the backfill replica, and only the ids the replica lacks are looked up again on the primary before they are counted or deleted, so a lagging replica cannot delete a message that was just written.
- Pacing and stopping follow the email attachment status backfill: one gate permit per page, `messages_per_second` (default 1000) for reads and deletes together, pages of `page_size` (default 500, at most 1000), and a stop with the last finished cursor on a 429, a cluster block or any failed delete. `after_message_id` resumes.
- `opensearch_client::chat_message_repair`: the page read (fails when any shard fails or the search times out, since a later page would skip what it missed) and a routed `_bulk` delete that counts deleted and already-gone documents and fails with `BulkItemsFailed` on any other failed item.
- README section, the route table, and the `AGENTS.md` of both crates.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
