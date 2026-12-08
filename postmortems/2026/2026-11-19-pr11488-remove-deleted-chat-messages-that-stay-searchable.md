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
source: enriched
---

# fix(search): remove deleted chat messages that stay searchable

[#11488](https://github.com/macro-inc/macro/pull/11488), merged 2026-11-19.

## Symptom

A chat could still appear in search for words found only in a deleted message.

## Root cause

The earlier single-message index delete matched a nonexistent field, leaving child message documents after their database rows were deleted.

## Fix

`crates/opensearch_client/src/chat_message_repair.rs` pages indexed messages, and the search-processing repair compares each page with existing source rows. It deletes indexed messages whose source rows are gone.

## How it was found

_not recorded_

## Prevention

The `chat_message_repair` tests in `opensearch_client` and `search_processing_service` cover paging, storage comparison, and deletion.

## Prior art

- [#11440](https://github.com/macro-inc/macro/pull/11440): Corrected the live delete path that left these historical documents behind.
