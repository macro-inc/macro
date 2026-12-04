---
pr: 7902
title: "fix(document-text-extractor): skip unopenable PDFs and deleted documents instead of retrying"
date: 2026-10-11
area: "document-text-extractor"
crates:
  - "document_text_extractor"
paths:
  - "Cargo.lock"
  - "services/document_text_extractor/Cargo.toml"
  - "services/document_text_extractor/fixtures/document_text.sql"
  - "services/document_text_extractor/src/handler/extract_text_citations.rs"
  - "services/document_text_extractor/src/service/db.rs"
  - "services/document_text_extractor/src/service/db/create_document_text.rs"
  - "services/document_text_extractor/src/service/db/create_document_text/test.rs"
severity: user-facing
source: enriched
---

# fix(document-text-extractor): skip unopenable PDFs and deleted documents instead of retrying

[#7902](https://github.com/macro-inc/macro/pull/7902), merged 2026-10-11.

## Symptom

The document text extraction Lambda repeatedly errored on PDFs that could not open and on converted PDFs for deleted documents.

## Root cause

Pdfium format and security failures reached retries as errors. A document deleted before the write could also cause a foreign-key failure in text persistence.

## Fix

Classify unopenable PDFs as skipped extraction outcomes. Handle the deleted-document case in `services/document_text_extractor/src/service/db/create_document_text/` so retries do not repeat a permanent failure.

## How it was found

Datadog error counts and matching deletion logs identified both patterns.

## Prevention

Add database coverage in `services/document_text_extractor/src/service/db/create_document_text/test.rs`.

## Prior art

None found.
