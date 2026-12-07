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
source: enriched
---

# fix(search): paginate unified search by distinct entity, not inner hit

[#4346](https://github.com/macro-inc/macro/pull/4346), merged 2026-06-25.

## Symptom

Multi-term content searches could return a short page of documents and a spurious continuation cursor when a few documents had many matching chunks.

## Root cause

`opensearch_client/src/search/unified.rs` counted expanded chunk hits against the page limit. The unified result merge also budgeted by hits without grouping them by entity.

## Fix

Apply the page limit to parent hits before expansion. Preserve all hits for chosen entities in `search_service/src/api/search/simple/simple_unified.rs` and compute continuation from distinct entity counts. Lower the document inner-hit cap from 100 to 10 per term.

## How it was found

_not recorded_

## Prevention

`opensearch_client/src/search/unified/test.rs` covers pagination with multiple chunks per entity. `search_service/src/api/search/simple/simple_unified/test.rs` covers distinct-entity merge and cursor behavior.

## Prior art

None found.
