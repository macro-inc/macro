---
pr: 8419
title: "fix(search): index unreadable PDFs by name instead of retrying them"
date: 2026-10-30
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/README.md"
  - "services/search_processing_service/src/parsers/pdf.rs"
  - "services/search_processing_service/src/parsers/pdf/test.rs"
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: enriched
---

# fix(search): index unreadable PDFs by name instead of retrying them

[#8419](https://github.com/macro-inc/macro/pull/8419), merged 2026-10-30.

## Symptom

The search consumer retried unreadable PDFs and then dropped them without indexing their names.

## Root cause

In `search_processing_service/src/parsers/pdf.rs`, password, format, and security failures reached the retryable error path. A name-only replacement also needed to apply to the currently served version.

## Fix

Treat these parser outcomes as unreadable and index the current PDF by name in `process/document/raw_document.rs`. Check the served version before replacing indexed content.

## How it was found

Search worker logs showed thousands of dropped events after repeated PDF password or format errors.

## Prevention

Add parser classification tests in `parsers/pdf/test.rs` and version and name-only behavior tests in `process/document/raw_document/test.rs`.

## Prior art

- [#7902](https://github.com/macro-inc/macro/pull/7902): Classified the same PDF errors as permanent in the document text extractor.
