---
pr: 903
title: "fix: docx save pdf modification data"
date: 2026-01-12
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/api/documents/get_full_pdf_modification_data.rs"
  - "rust/cloud-storage/document_storage_service/src/api/documents/save_document/save_document_handler.rs"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-602ab8cc5ef7a8f1756eddb3ba04498975d1bf2b14483da52fed14c2e6a9c92f.json"
  - "rust/cloud-storage/macro_db_client/.sqlx/query-c4d8423378131db13674490b01c0d704ba162e0b774d06525c3fbe79a4a08b23.json"
  - "rust/cloud-storage/macro_db_client/src/document/get_document.rs"
severity: user-facing
source: enriched
---

# fix: docx save pdf modification data

[#903](https://github.com/macro-inc/macro/pull/903), merged 2026-01-12.

## Symptom

An Office document converted to PDF could not retain PDF modifications.

## Root cause

`save_document_handler` took a separate branch for `FileType::Docx`, and `get_full_pdf_modification_data.rs` returned empty modification data for that type.

## Fix

The save handler maps `Docx` to `Pdf` before dispatch. The read handler fetches stored PDF modifications for both file types.

## How it was found

The PR body reports observing that converted documents never saved modification data.

## Prevention

No new regression test added.

## Prior art

None found.
