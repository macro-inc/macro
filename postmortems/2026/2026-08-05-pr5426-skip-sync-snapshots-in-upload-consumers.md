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
source: backfilled
---

# fix(document-upload): skip sync snapshots in upload consumers

[#5426](https://github.com/macro-inc/macro/pull/5426), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Recognize `sync_service_snapshot/{document_id}` as a valid S3 key variant.
- Skip snapshot objects in text extraction, search upload relaying, and upload finalization.
- Add parser and accessor coverage for snapshot keys.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
