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
source: enriched
---

# fix(search): fail a document event when its markdown cannot be parsed

[#11435](https://github.com/macro-inc/macro/pull/11435), merged 2026-11-19.

## Symptom

Search could show older Markdown text while the indexing event appeared successful.

## Root cause

`update_search_with_sync_document` fell back to the stored file after any Lexical parse or fetch failure, even when the file predated the event.

## Fix

`lexical_client` preserves the response status, and the indexer falls back only on Lexical's document-not-found response. Other failures propagate for retry.

## How it was found

A week of service logs showed the fallback followed Lexical 5xx responses.

## Prevention

`services/search_processing_service/src/process/document/raw_document/test.rs` covers fallback and error handling.

## Prior art

- [#7890](https://github.com/macro-inc/macro/pull/7890): corrected the owner used by the same stored-file fallback.
