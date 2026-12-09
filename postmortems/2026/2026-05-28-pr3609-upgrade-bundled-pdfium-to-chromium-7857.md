---
pr: 3609
title: "fix(search): upgrade bundled pdfium to chromium/7857"
date: 2026-05-28
area: "search"
crates: []
paths:
  - "rust/cloud-storage/document_text_extractor/pdfium-lib/linux/libpdfium.so"
  - "rust/cloud-storage/document_text_extractor/pdfium-lib/macos/libpdfium.dylib"
  - "rust/cloud-storage/search_processing_service/pdfium-lib/linux/libpdfium.so"
  - "rust/cloud-storage/search_processing_service/pdfium-lib/macos/libpdfium.dylib"
severity: user-facing
source: enriched
---

# fix(search): upgrade bundled pdfium to chromium/7857

[#3609](https://github.com/macro-inc/macro/pull/3609), merged 2026-05-28.

## Symptom

PDF processing failed with a `DlSym` error at `Pdfium::bind_to_library`.

## Root cause

The bundled PDFium libraries lacked `FPDFFormObj_RemoveObject`, which `pdfium-render` 0.8.28 requires during binding.

## Fix

The `pdfium-lib` folders in `document_text_extractor` and `search_processing_service` update the Linux and macOS binaries to Chromium build 7857. The updated libraries supply the required symbol.

## How it was found

The binding failure surfaced as a `DlSym` error.

## Prevention

No new regression test added.

## Prior art

None found.
