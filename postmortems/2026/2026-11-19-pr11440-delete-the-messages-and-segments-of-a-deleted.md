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
source: enriched
---

# fix(search): delete the messages and segments of a deleted chat or call

[#11440](https://github.com/macro-inc/macro/pull/11440), merged 2026-11-19.

## Symptom

Deleting chats or call records left their indexed messages or segments behind. Removing one chat message could also leave its indexed hit.

## Root cause

Delete queries matched parent-only identifiers or fields absent from the child search document.

## Fix

The chat and call deletes select children by their parent relation, and individual message deletion matches its indexed identity. The shared delete-by-query helper reads the complete response.

## How it was found

Local tests against scratch OpenSearch indices reproduced leftover children.

## Prevention

`opensearch_client/src/delete/chat/test.rs`, `call_record/test.rs`, and `by_query/test.rs` exercise child deletion and delete responses.

## Prior art

None found.
