---
pr: 4620
title: "fix(search): index parent-only docs for non-searchable file types"
date: 2026-07-08
area: "search"
crates: []
paths:
  - "rust/cloud-storage/opensearch_client/src/document.rs"
  - "rust/cloud-storage/opensearch_client/src/upsert/document.rs"
  - "rust/cloud-storage/opensearch_client/src/upsert/document/test.rs"
  - "rust/cloud-storage/search_processing_service/src/process/document/mod.rs"
  - "rust/cloud-storage/search_processing_service/src/process/document/raw_document.rs"
severity: user-facing
source: enriched
---

# fix(search): index parent-only docs for non-searchable file types

[#4620](https://github.com/macro-inc/macro/pull/4620), merged 2026-07-08.

## Symptom

Files without searchable content, including images, were missing from server-side name and property-filter search. Property updates found no index entry to patch.

## Root cause

The document indexing path skipped non-searchable formats and returned early for images instead of writing a parent document.

## Fix

Add a parent-only upsert in `opensearch_client/src/upsert/document.rs` and route files without searchable content through it in `raw_document.rs`. Include images in the extraction consumer path so their names and properties can be indexed.

## How it was found

_not recorded_

## Prevention

`parent_only_bulk_body_writes_parent_and_no_children` in `opensearch_client/src/upsert/document/test.rs` verifies routing, parent metadata and properties, and the absence of content fields.

## Prior art

None found.
