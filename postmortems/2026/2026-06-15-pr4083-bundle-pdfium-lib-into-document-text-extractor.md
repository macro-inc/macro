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
source: backfilled
---

# fix(ci): bundle pdfium lib into document-text-extractor lambda zip

[#4083](https://github.com/macro-inc/macro/pull/4083), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The nix/crane lambda packaging from #3948 zipped only the bootstrap binary and never replicated document_text_extractor's `cargo lambda build --include ./pdfium-lib/linux`, so the deployed package shipped without libpdfium.so and the handler failed to dlopen it on startup (`LoadLibraryError` at main.rs:57). This adds `pdfium-lib/linux/` back into the lambda's bootstrap.zip at the relative path the runtime expects; confirmed the live dev package was missing it. document_text_extractor is the only deployed lambda using `--include`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
