---
pr: 4346
title: "fix(search): paginate unified search by distinct entity, not inner hit"
date: 2026-06-25
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/search/documents.rs"
  - "rust/cloud-storage/opensearch_client/src/search/unified.rs"
  - "rust/cloud-storage/opensearch_client/src/search/unified/test.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): paginate unified search by distinct entity, not inner hit

[#4346](https://github.com/macro-inc/macro/pull/4346), merged 2026-06-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Multi-term partial content search expands each document into one hit per matching chunk, so the page budget and cursor counted chunks rather than distinct entities — a couple of chunk-heavy documents exhausted the page and emitted a spurious "more results" cursor. This counts distinct parent entities instead (top-level OpenSearch hits plus an entity-keyed merge that keeps all of an entity's hits), and separately lowers the per-term inner-hits cap from 100 to 10 to bound highlight cost and response size.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
