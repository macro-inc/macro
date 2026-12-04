---
pr: 11368
title: "fix(search): delete a removed email message by id without forcing a refresh"
date: 2026-11-18
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/AGENTS.md"
  - "crates/opensearch_client/src/delete/email.rs"
  - "crates/opensearch_client/src/delete/email/test.rs"
  - "crates/opensearch_client/src/email.rs"
  - "crates/opensearch_client/src/error.rs"
  - "crates/opensearch_client/src/test_support.rs"
  - "crates/opensearch_client/src/upsert/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/email.rs"
  - "services/search_processing_service/src/inbound/kafka_consumer/test.rs"
  - "services/search_processing_service/src/process/email/remove.rs"
severity: user-facing
source: backfilled
---

# fix(search): delete a removed email message by id without forcing a refresh

[#11368](https://github.com/macro-inc/macro/pull/11368), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A deleted email message left search through `delete_email_message`: a delete-by-query on `message_id` with `refresh=true`. Every delete that removed a document therefore forced a refresh of every shard of the email index. Under a steady write load, each forced refresh flushes all buffered writes. When one inbox produces a dense run of `email.message_deleted` events (or of spam and trash `email.message_received` events, which take the same path), its partition spends seconds on every delete, and the next sixteen events queue behind each worker.

## Fix

- The message's document under the thread its event names is deleted by id (`{thread_id}:{message_id}`). A delete by id finds the document whether or not a refresh has made it searchable.
- A delete-by-query then removes copies of the message indexed under other threads. It is the query #11281 added for moved messages (`delete_outside_thread_pass`: `message_id`, with the event's thread left out). Leaving that thread out matters here: the query's search still sees the document deleted in the first step until the next refresh, and deleting it again would count as a version conflict.
- Neither request forces a refresh. The recheck pass is unchanged: when a copy changed mid-query, or was deleted by an earlier event within one refresh interval, it refreshes once and deletes again, then fails if the copy keeps changing.
- A thread page delete (`delete_email_messages`) that meets version conflicts now refreshes the index before it fails. A by-id deletion that no refresh has reached yet counts as a conflict in the page's delete-by-query, and a query that deleted nothing forces no refresh. Without this, a thread reindex that deletes a message a single delete removed moments before would meet the same conflict on every retry until a scheduled refresh, and could be dropped. The page still fails on a conflict, so the retry rereads the thread as before.
- `RemoveMessage` now carries the event's thread id. `email.message_deleted`, `email.message_received` and `email.message_draft_synced` all have one.
- The client span records `deleted` (total), `other_threads` (copies found outside the event's thread) and `passes`.
- `test_support::serve_script` (from #11262) also returns each request's body, so these tests and #11262's share one scripted server.
- Tests:
  - The single-message delete sends the by-id delete, then the delete-by-query with the id excluded and no refresh; a message never indexed under its thread is still swept elsewhere; only a missing-document 404 is harmless.
  - A conflicted page delete refreshes before it fails.
  - Against a real OpenSearch: an event-thread document already searchable, with a copy under another thread; a document deleted before any refresh; a repeat delete within the interval. None forces a refresh, and a page delete of the same message right after fails once and then succeeds.

This follows the inbox delete in #11262, which forces no refresh and relies on the scheduled one, and the agent-session reconcile, which deletes known ids first and leaves them out of its sweep (`crates/opensearch_client/AGENTS.md`).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/opensearch_client/src/test_support.rs`

## Prior art

_not recorded_
