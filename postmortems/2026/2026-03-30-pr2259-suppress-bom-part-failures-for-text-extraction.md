---
pr: 2259
title: "fix: suppress bom part failures for text extraction"
date: 2026-03-30
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/document_text_extractor/src/handler/extract_text_citations.rs"
  - "rust/cloud-storage/s3_key/src/document_key.rs"
  - "rust/cloud-storage/s3_key/src/document_key/test.rs"
  - "rust/cloud-storage/search_upload_handler/src/handler.rs"
  - "rust/cloud-storage/target/lambda/document_text_extractor/bootstrap.zip"
  - "rust/cloud-storage/target/lambda/search_upload_handler/bootstrap.zip"
severity: user-facing
source: backfilled
---

# fix: suppress bom part failures for text extraction

[#2259](https://github.com/macro-inc/macro/pull/2259), merged 2026-03-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- also prevents search upload from indexing bom parts

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
