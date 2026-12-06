---
pr: 7899
title: "fix(dss): load the document before internal routes that need it"
date: 2026-10-11
area: "dss"
crates:
  - "document_storage_service"
paths:
  - "services/document_storage_service/src/api/internal.rs"
severity: user-facing
source: enriched
---

# fix(dss): load the document before internal routes that need it

[#7899](https://github.com/macro-inc/macro/pull/7899), merged 2026-10-11.

## Symptom

The internal document-version key endpoint returned HTTP 500 for all 525 requests observed in the trace window.

## Root cause

The internal router omitted the middleware that inserts `Extension<DocumentBasic>`. `DocumentAccessExtractor` returned an internal error before the handler could run.

## Fix

`services/document_storage_service/src/api/internal.rs` attaches document existence middleware to the internal routes that need the loaded document. That supplies the extension before extractor and handler reads.

## How it was found

APM showed the 500s and document access extraction errors before I/O.

## Prevention

No new regression test added.

## Prior art

None found.
