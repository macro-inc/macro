---
pr: 7890
title: "fix(search): read the markdown fallback under the stored document owner"
date: 2026-10-12
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/process/document/raw_document.rs"
  - "services/search_processing_service/src/process/document/raw_document/test.rs"
severity: user-facing
source: enriched
---

# fix(search): read the markdown fallback under the stored document owner

[#7890](https://github.com/macro-inc/macro/pull/7890), merged 2026-10-12.

## Symptom

Markdown documents could be dropped from search indexing when snapshot parsing failed.

## Root cause

The raw fallback in `raw_document.rs` tried to derive the storage owner from the extraction message's user ID. Sync extraction messages had no usable owner principal there.

## Fix

`services/search_processing_service/src/process/document/raw_document.rs` builds the raw object key under the stored document owner. The helper also preserves the superseded-version check.

## How it was found

Search-processing logs showed owner-principal errors followed by exhausted retries, and snapshot parser warnings identified the fallback trigger.

## Prevention

`raw_document/test.rs` adds `raw_document_key_is_under_the_stored_owner`.

## Prior art

None found.
