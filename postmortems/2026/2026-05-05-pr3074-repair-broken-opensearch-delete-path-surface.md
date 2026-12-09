---
pr: 3074
title: "fix(search): repair broken OpenSearch delete path + surface deleted_at"
date: 2026-05-05
area: "search"
crates: []
paths:
  - "js/app/packages/service-clients/service-cognition/generated/tools/schemas.ts"
  - "js/app/packages/service-clients/service-cognition/generated/tools/types.ts"
  - "js/app/packages/service-clients/service-search/generated/models/channelSearchResult.ts"
  - "js/app/packages/service-clients/service-search/generated/models/channelSearchResultDeletedAt.ts"
  - "js/app/packages/service-clients/service-search/generated/models/index.ts"
  - "js/app/packages/service-clients/service-search/openapi.json"
  - "rust/cloud-storage/.sqlx/query-13a3a2c05506fe36d0420c3ed6eb711ece07b50c77690ce7ef2336c9390896d4.json"
  - "rust/cloud-storage/.sqlx/query-317f05707fdc73269f3017a3bb96d55b7327338bf5e52dfaad106b4b492cbb8e.json"
  - "rust/cloud-storage/.sqlx/query-7e30c2f23eec4e4131e6463f0b05722b1dd8b220025c72ec4c70772251b03656.json"
  - "rust/cloud-storage/.sqlx/query-8a64d1a5859b13c18516410d4fd512dd8b1359893d3e414b18f082fb48bfd907.json"
  - "rust/cloud-storage/.sqlx/query-a7546aa6e8594ac3e66cd708f033fab241312305c74f1bcdb32b96e924030b1d.json"
  - "rust/cloud-storage/.sqlx/query-b4610bd3a0c3e13755b2f9500f9ee6c70139ba5411aae2fe0bb67040ff4060ba.json"
  - "rust/cloud-storage/.sqlx/query-d20bc5b5dfecf0a2ef4b7d77b9090ad28584cd0a1fd24460096b6a5097a870ac.json"
  - "rust/cloud-storage/.sqlx/query-ded3c77986c957d0b5edbfb5e04cb63ffd5becc08d842380dd9f89767e139a5d.json"
  - "rust/cloud-storage/comms_db_client/src/messages/get_deleted_ats.rs"
  - "rust/cloud-storage/comms_db_client/src/messages/mod.rs"
  - "rust/cloud-storage/macro_db_client/src/chat/get.rs"
  - "rust/cloud-storage/macro_db_client/src/document/get_documents_search.rs"
  - "rust/cloud-storage/models_search/src/channel.rs"
  - "rust/cloud-storage/opensearch_client/src/delete/channel.rs"
  - "rust/cloud-storage/opensearch_client/src/delete/chat.rs"
  - "rust/cloud-storage/opensearch_client/src/delete/document.rs"
  - "rust/cloud-storage/opensearch_client/src/delete/email.rs"
  - "rust/cloud-storage/opensearch_client/src/email.rs"
  - "rust/cloud-storage/opensearch_client/src/upsert/chat_message.rs"
  - "rust/cloud-storage/opensearch_client/src/upsert/document.rs"
  - "rust/cloud-storage/search_processing_service/src/process/channel.rs"
  - "rust/cloud-storage/search_processing_service/src/process/chat.rs"
  - "rust/cloud-storage/search_processing_service/src/process/document/document_info.rs"
  - "rust/cloud-storage/search_processing_service/src/process/document/raw_document.rs"
  - "rust/cloud-storage/search_service/src/api/search/channel.rs"
  - "rust/cloud-storage/search_service/src/api/search/channel/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/unified/test.rs"
severity: user-facing
source: enriched
---

# fix(search): repair broken OpenSearch delete path + surface deleted_at

[#3074](https://github.com/macro-inc/macro/pull/3074), merged 2026-05-05.

## Symptom

Deleted channels, chats, documents, and emails could remain in search because index delete requests matched no records.

## Root cause

The search upsert records moved to `entity_id` in #181, but `opensearch_client/src/delete` still queried the old ID field names.

## Fix

The delete helpers use `entity_id`. Channel search results expose message deletion state and drop hits without a database row, while search-processing updates remove indexed entries for soft-deleted entities.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#181](https://github.com/macro-inc/macro/pull/181): renamed the indexed identifier fields that the delete queries must match.
- [#200](https://github.com/macro-inc/macro/pull/200): addressed deleted documents surfacing in search.
