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
source: backfilled
---

# fix(document-text-extractor): skip unopenable PDFs and deleted documents instead of retrying

[#7902](https://github.com/macro-inc/macro/pull/7902), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

- **Unopenable PDFs.** Pdfium returns `FormatError` for bytes that aren't a parseable PDF and `SecurityError` for an unsupported security handler. Every attempt gets the same result. The handler already warns and skips on the sibling `PasswordError`. These two returned `Err`, so Lambda retried them and every attempt was logged at error.
- **Deleted documents.** Converted PDFs skip the `Document.fileType` lookup, because the object is known to be a PDF, so nothing checks that the document still exists. When a DOCX is deleted before its `converted.pdf` event is processed, the `DocumentText` insert fails on its only foreign key, the one to `Document`. Retrying can't succeed.

## Fix

- `FormatError` and `SecurityError` now warn and skip, the same as `PasswordError`. Other Pdfium errors still fail.
- `create_document_text` now returns `DocumentTextOutcome::{Stored, DocumentMissing}`, and a foreign-key violation maps to `DocumentMissing`. The handler logs that case at warn and returns before inserting references. Other DB errors still fail and are retried.

## How it was found

_not recorded_

## Prevention

- New DB test `text_for_a_deleted_document_is_reported_missing_instead_of_failing`. It runs against a local Postgres migrated to `origin/main` via `MACRO_DB_MIGRATIONS` and checks `Stored` for an existing document and `DocumentMissing` for a missing one.
  - It passed before `cargo fmt` re-wrapped two lines. After formatting, the rerun couldn't create a test database because the local Docker disk was full. The formatted code was re-verified with clippy and `cargo test --no-run`.
- A scratch end-to-end run of `extract_text_from_document` with mocked S3 and DB, using the real local macOS Pdfium library. It isn't committed because it binds a platform library.
  - Pdfium loads `<html>not a pdf</html>` as `FormatError`, and the extractor returns `Ok(None)` without touching the DB.
  - A valid PDF whose document is missing returns `Ok(None)` without inserting references.
  - A valid PDF with a live document still stores its text and references.
- `cargo clippy -p document_text_extractor --all-targets -- -D warnings` and `just check`: OK.


<div><a href="https://cursor.com/agents/bc-ef68644a-b987-5851-a08c-841d4bec97da?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ef68644a-b987-5851-a08c-841d4bec97da&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
