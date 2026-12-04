---
pr: 3412
title: "fix(search): convert documents backfill to keyset pagination"
date: 2026-05-20
area: "search"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-91368040542b31a69ae76bfc12b127970920fb761ec08d3303bffc94402b984e.json"
  - "rust/cloud-storage/macro_db_client/migrations/20260520180000_document_updated_at_id_keyset_index.sql"
  - "rust/cloud-storage/macro_db_client/src/document/get_documents_search.rs"
  - "rust/cloud-storage/model/src/document/mod.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/models.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/ports.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/service.rs"
  - "rust/cloud-storage/search_processing_service/src/domain/service/test.rs"
  - "rust/cloud-storage/search_processing_service/src/outbound/source.rs"
severity: user-facing
source: backfilled
---

# fix(search): convert documents backfill to keyset pagination

[#3412](https://github.com/macro-inc/macro/pull/3412), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Offset-based pagination scaled query duration linearly with scan depth, eventually exceeding the streaming-replica's `max_standby_streaming_delay` and cancelling the backfill (~250k rows in, twice in prod). This switches the documents source to a `(createdAt, id)` keyset cursor backed by a new index so page fetches stay O(log n) regardless of depth. Other entities are still on offset and can be migrated separately.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
