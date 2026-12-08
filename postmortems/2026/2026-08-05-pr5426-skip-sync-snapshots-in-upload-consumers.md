---
pr: 5426
title: "fix(document-upload): skip sync snapshots in upload consumers"
date: 2026-08-05
area: "document-upload"
crates:
  - "document_text_extractor"
  - "s3_key"
  - "search_upload_handler"
paths:
  - "crates/s3_key/src/document_key.rs"
  - "crates/s3_key/src/document_key/test.rs"
  - "services/document_text_extractor/src/handler/extract_text_citations.rs"
  - "services/search_upload_handler/src/handler.rs"
severity: user-facing
source: enriched
---

# fix(document-upload): skip sync snapshots in upload consumers

[#5426](https://github.com/macro-inc/macro/pull/5426), merged 2026-08-05.

## Symptom

Sync snapshot uploads were not recognized as a distinct key variant by document upload consumers.

## Root cause

In `crates/s3_key/src/document_key.rs`, `DocumentKey` lacked a variant for sync service snapshots.

## Fix

Add `SyncServiceSnapshot` with parsing and document ID access. Skip that variant in the document text extraction and search upload handlers before normal processing.

## How it was found

_not recorded_

## Prevention

Add snapshot parser and accessor coverage in `crates/s3_key/src/document_key/test.rs`.

## Prior art

None found.
