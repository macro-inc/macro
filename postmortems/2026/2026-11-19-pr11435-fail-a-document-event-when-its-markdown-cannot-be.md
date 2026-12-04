---
pr: 11435
title: "fix(search): fail a document event when its markdown cannot be parsed"
date: 2026-11-19
area: "search"
crates:
  - "lexical_client"
  - "search_processing_service"
paths:
  - "crates/lexical_client/Cargo.toml"
  - "crates/lexical_client/src/parse_markdown.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): fail a document event when its markdown cannot be parsed

[#11435](https://github.com/macro-inc/macro/pull/11435), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

When the lexical service could not turn a markdown document into search text, the indexer indexed the document's stored file instead. That file can be older than the edit being indexed, so search showed an earlier version while the event read as indexed.

A week of production logs shows every fallback followed a 5xx from the lexical service: mostly a sync-service timeout surfacing as a generic 500, then conversion failures and gateway 502/503s. None was lexical's "Document not found".

## Fix

- `lexical_client::parse_markdown::UnexpectedResponse`: a non-200 answer now carries its status. Its message is still the answer's body, so other callers' errors read the same. `is_document_not_found` matches only lexical's own `{"message":"Document not found"}` 404, not a route or gateway 404.
- `update_search_with_sync_document`:
  - lexical's "Document not found" (the sync service holds no copy, so the stored file is the latest content) still falls back to the stored file;
  - a message with `index_override` (a rebuild into a new index) still falls back too, since a document missing from the rebuilt index is worse than one that may be older;
  - any other failure fails the event, which the consumer retries like any other failed event.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
