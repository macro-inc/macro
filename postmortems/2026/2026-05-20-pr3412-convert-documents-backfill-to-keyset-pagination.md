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
source: enriched
---

# fix(search): convert documents backfill to keyset pagination

[#3412](https://github.com/macro-inc/macro/pull/3412), merged 2026-05-20.

## Symptom

The document search backfill was canceled twice around 250,000 rows into the scan on the streaming replica.

## Root cause

Offset pagination in `get_documents_for_search` became slower as the scan progressed and ultimately exceeded the replica's standby delay.

## Fix

Switch document pages to an `(updatedAt, id)` cursor and use update timestamps for incremental cutoff filters. Carry the cursor through the backfill service and add the matching concurrent index in `20260520180000_document_updated_at_id_keyset_index.sql`.

## How it was found

The PR body records both replica cancellations and the approximate scan depth.

## Prevention

No new regression test added.

## Prior art

None found.
