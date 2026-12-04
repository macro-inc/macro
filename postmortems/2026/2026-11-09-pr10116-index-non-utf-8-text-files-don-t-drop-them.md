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
source: backfilled
---

# fix(search-processing): index non-UTF-8 text files, don't drop them

[#10116](https://github.com/macro-inc/macro/pull/10116), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

The search processing service drops HTML documents instead of indexing them. In production logs over the last 14 days, 2,665 distinct `Htm` documents and 2 `Csv` documents were dropped after three attempts, each failing with:

```
{id} Htm unable to update search with raw document
Caused by: invalid utf-8 sequence of 1 bytes from index N
```

`update_search_with_raw_document` decoded text-like files (HTML, code, plain text, and the legacy markdown fallback) with a strict `String::from_utf8(content)?`. A file saved in a legacy single-byte encoding, such as a Windows-1252 page, fails that decode identically on every attempt. The Kafka consumer then retries it three times and drops the event, so the document never reaches search, not even by name. `FromUtf8Error` produces exactly the logged message, and its one-byte failures at varying offsets are what Windows-1252 or Latin-1 bytes look like. The drops go back to the start of the log window and no search-processing parsing code changed recently, so this is a long-standing gap that the uploaded files expose, not a regression. A recent alert fired on a burst of 87 such drops. They are unrelated to the OpenSearch connection resend fix in #9719.

With the old strict decode restored, the new integration tests fail with the production error (`invalid utf-8 sequence of 1 bytes from index 29`, and so on). With this change they pass.

## Fix

```
bytes ── valid UTF-8? ── yes ─▶ indexed unchanged (same as before)
            │ no
            ▼
   BOM?  ─▶ that encoding (UTF-16LE/BE, UTF-8)
   HTML with charset= in the first 1024 bytes? ─▶ declared encoding (UTF-16 label means UTF-8)
   otherwise ─▶ UTF-8, malformed bytes replaced with U+FFFD
            │
   more than 1 in 10 characters replaced? ── yes ─▶ name-only (existing unreadable-file path)
            │ no
            ▼
        content indexed
```

Decoding is deterministic, so none of these outcomes returns an error and nothing is retried. Transient failures (S3, Postgres, OpenSearch) still return errors and keep the existing retry behavior.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
