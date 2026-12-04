---
pr: 10116
title: "fix(search-processing): index non-UTF-8 text files, don't drop them"
date: 2026-11-09
area: "search-processing"
crates:
  - "search_processing_service"
paths:
  - "Cargo.lock"
  - "services/search_processing_service/Cargo.toml"
  - "services/search_processing_service/fixtures/text_documents.sql"
  - "services/search_processing_service/src/parsers/mod.rs"
  - "services/search_processing_service/src/parsers/text.rs"
  - "services/search_processing_service/src/parsers/text/test.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: enriched
---

# fix(search-processing): index non-UTF-8 text files, don't drop them

[#10116](https://github.com/macro-inc/macro/pull/10116), merged 2026-11-09.

## Symptom

Search dropped some HTML, CSV, and other text files after repeated invalid UTF-8 errors.

## Root cause

In `update_search_with_raw_document`, strict UTF-8 decoding failed permanently for text in other encodings. The consumer treated those failures as retryable.

## Fix

Use `decode_text` in `search_processing_service/src/parsers/text.rs` to preserve valid UTF-8 and handle BOM-marked, declared, or damaged text. Index binary inputs by name alone.

## How it was found

An alert and production logs showed a burst of dropped documents after identical decoding errors.

## Prevention

Add charset and binary cases in `parsers/text/test.rs` and fixture-backed indexing tests in `process/document/raw_document/test.rs`.

## Prior art

- [#8419](https://github.com/macro-inc/macro/pull/8419): Earlier search consumer fix for another permanent parsing failure that left files unindexed.
