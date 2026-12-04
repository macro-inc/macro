---
pr: 200
title: "fix: search surfacing deleted documents"
date: 2025-11-19
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/macro_db_client/.sqlx/query-1d6e4800a6f297b505d4fa0cc84ac66002ff276389ca3ba736a417cca0b04d35.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-7e8af5b9c65f85d340332199ee9f3ec43f5f0132b187cbff40a8086a0c548995.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-9b4a72a38a9c07c192f92d6cf883dfb65e04ec3553e7b85a0d6f356f4ef55aa7.json"
  - "rust/cloud-storage/macro_db_client/src/chat/get.rs"
  - "rust/cloud-storage/macro_db_client/src/document/get_document_history.rs"
  - "rust/cloud-storage/macro_db_client/src/projects/get_project_history.rs"
  - "rust/cloud-storage/models_search/src/channel.rs"
  - "rust/cloud-storage/models_search/src/chat.rs"
  - "rust/cloud-storage/models_search/src/document.rs"
  - "rust/cloud-storage/models_search/src/project.rs"
  - "rust/cloud-storage/search_service/src/api/search/channel.rs"
  - "rust/cloud-storage/search_service/src/api/search/channel/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/chat.rs"
  - "rust/cloud-storage/search_service/src/api/search/chat/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/document.rs"
  - "rust/cloud-storage/search_service/src/api/search/document/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/email/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/project.rs"
severity: user-facing
source: enriched
---

# fix: search surfacing deleted documents

[#200](https://github.com/macro-inc/macro/pull/200), merged 2025-11-19.

## Symptom

Search results included soft-deleted documents.

## Root cause

The history queries dropped soft-deleted rows before search metadata enrichment, so the response could not distinguish a deleted entity from one with missing metadata.

## Fix

The history queries in `macro_db_client` now return `deleted_at` for chats, documents, and projects. The response models carry optional database metadata, and search filters response items with a populated deletion timestamp.

## How it was found

_not recorded_

## Prevention

The diff changes search tests in `search_service/src/api/search/channel/test.rs`, `chat/test.rs`, `document/test.rs`, and `email/test.rs` under the same search directory.

## Prior art

None found.
