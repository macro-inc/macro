---
pr: 7770
title: "fix(documents): ensure view access for job processing results"
date: 2026-10-08
area: "documents"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/src/api/documents.rs"
  - "services/document_storage_service/src/api/documents/job_processing_result.rs"
severity: user-facing
source: enriched
---

# fix(documents): ensure view access for job processing results

[#7770](https://github.com/macro-inc/macro/pull/7770), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

The job-processing result route in `documents.rs` registered its handler without document existence middleware, and the handler did not extract a view-access receipt.

## Fix

The route loads the document via `ensure_document_exists_middleware`. `job_processing_result_handler` now requires `DocumentAccessExtractor<ViewAccessLevel, ...>` before returning results.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
