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
source: enriched
---

# fix: suppress bom part failures for text extraction

[#2259](https://github.com/macro-inc/macro/pull/2259), merged 2026-03-30.

## Symptom

DOCX BOM parts triggered text extraction failures and could be sent for search indexing.

## Root cause

`DocumentKey::from_s3_key` required a two- or three-segment path. Content-addressed BOM
parts have a single SHA-256 segment and no document ID.

## Fix

`rust/cloud-storage/s3_key/src/document_key.rs` recognizes a SHA-256 key as `BomPart`
and makes document IDs optional.
`document_text_extractor/src/handler/extract_text_citations.rs` and
`search_upload_handler/src/handler.rs` skip these keys.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/s3_key/src/document_key/test.rs` adds `test_bom_part_key` for
parsing, absent document and version IDs, and round-trip serialization.

## Prior art

None found.
