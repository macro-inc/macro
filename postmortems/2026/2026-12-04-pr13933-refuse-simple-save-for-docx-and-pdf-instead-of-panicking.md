---
pr: 13933
title: "fix(documents): refuse simple_save for Docx and PDF instead of panicking"
date: 2026-12-04
area: "documents"
crates:
  - "model"
  - "macro_db_client"
  - "document_storage_service"
paths:
  - "crates/model/src/document.rs"
  - "crates/model/src/document/file_type.rs"
  - "crates/model/src/document/file_type/tests.rs"
  - "crates/macro_db_client/src/document/save_document.rs"
  - "services/document_storage_service/src/api/documents/simple_save.rs"
severity: user-facing
source: written
---

# fix(documents): refuse simple_save for Docx and PDF instead of panicking

[#13933](https://github.com/macro-inc/macro/pull/13933), merged 2026-12-04.

## Symptom

`PUT /documents/{id}/simple_save` on a Docx document panicked the request in the storage
service instead of answering with an error. On a PDF it quietly wrote a new version that skipped
the PDF save path.

## Root cause

The handler's Docx/PDF guard only logged "cannot simple save file of this type" and fell through.
It then called `save_document(.., FileType::Docx, .., None)`, whose Docx branch did
`document_bom_parts.expect("bom parts should be present for docx documents")`.

## Fix

`model::document::check_simple_save` decides which file types `simple_save` takes and returns a
typed `SimpleSaveRefusal` for images, Docx and PDF; the handler answers 400 with it before reading
the body. `save_document` returns an error instead of panicking when a Docx version has no bom parts.

## How it was found

Code reading while wiring presentation saves through `simple_save`.

## Prevention

Unit tests on `check_simple_save` (added red first) pin which types are refused. The
guard is a returned `Result`, so it can't be a log-only check again; the `.expect` on a
request path is gone (CS-57).

## Prior art

- [#903](https://github.com/macro-inc/macro/pull/903) (`postmortems/2026/2026-01-12-pr903-docx-save-pdf-modification-data.md`): Docx and PDF save routing is coupled by file type; check both paths together.
- [#2259](https://github.com/macro-inc/macro/pull/2259) (`postmortems/2026/2026-03-30-pr2259-suppress-bom-part-failures-for-text-extraction.md`): code that assumes a Docx always has bom parts is fragile.
