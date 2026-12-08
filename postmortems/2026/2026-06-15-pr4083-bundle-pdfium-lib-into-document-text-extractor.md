---
pr: 4083
title: "fix(ci): bundle pdfium lib into document-text-extractor lambda zip"
date: 2026-06-15
area: "ci"
crates: []
paths:
  - ".github/scripts/build-cloud-storage-lambdas-nix.sh"
  - "flake.nix"
severity: ci
source: enriched
---

# fix(ci): bundle pdfium lib into document-text-extractor lambda zip

[#4083](https://github.com/macro-inc/macro/pull/4083), merged 2026-06-15.

## Symptom

The document text extractor Lambda failed at startup with `LoadLibraryError`.

## Root cause

The Lambda packaging added by #3948 zipped the bootstrap binary without the Pdfium library directory expected by the runtime.

## Fix

The packaging rule in `flake.nix` includes `pdfium-lib/linux` in the extractor's zip. The library is now at the relative path the handler opens.

## How it was found

Inspection of the deployed development zip confirmed that the library was missing.

## Prevention

`.github/scripts/build-cloud-storage-lambdas-nix.sh` fails the build if the extractor zip lacks `pdfium-lib/linux/libpdfium.so`.

## Prior art

- [#3948](https://github.com/macro-inc/macro/pull/3948): Introduced the Lambda zip packaging that dropped the bundled library.
