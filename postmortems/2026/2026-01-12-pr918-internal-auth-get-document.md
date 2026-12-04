---
pr: 918
title: "fix(dss): internal auth get document"
date: 2026-01-12
area: "dss"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/comms/src/domain/models/channel_name.rs"
  - "rust/cloud-storage/comms/src/domain/models/channel_name/tests.rs"
  - "rust/cloud-storage/document_storage_service/Cargo.toml"
  - "rust/cloud-storage/document_storage_service/src/api/documents/get_document.rs"
severity: user-facing
source: enriched
---

# fix(dss): internal auth get document

[#918](https://github.com/macro-inc/macro/pull/918), merged 2026-01-12.

## Symptom

Internal calls to get a document could fail access extraction.

## Root cause

The `get_document` handler required `DocumentAccessExtractor<ViewAccessLevel>` before it could consider the optional internal-user extension.

## Fix

`rust/cloud-storage/document_storage_service/src/api/documents/get_document.rs` selects the access level from either supported authentication path and returns unauthorized when neither is available. Separately, `comms/src/domain/models/channel_name.rs` reports direct-message naming failures through tracing while retaining the fallback name.

## How it was found

A report in the bug-report channel identified the document access issue.

## Prevention

`rust/cloud-storage/comms/src/domain/models/channel_name/tests.rs` updates the direct-message naming assertions for the new result type.

## Prior art

None found.
