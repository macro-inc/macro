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
source: backfilled
---

# fix(search): upgrade bundled pdfium to chromium/7857

[#3609](https://github.com/macro-inc/macro/pull/3609), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Refreshes the bundled PDFium binaries (Linux x64 + macOS arm64, used by `search_processing_service` and `document_text_extractor`) to bblanchon `chromium/7857`. The old binaries did not export `FPDFFormObj_RemoveObject`, which `pdfium-render` 0.8.28 requires, so every PDF was failing at `Pdfium::bind_to_library` with a `DlSym` error.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
