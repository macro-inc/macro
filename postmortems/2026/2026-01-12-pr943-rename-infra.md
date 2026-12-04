---
pr: 943
title: "fix(lambda): rename infra"
date: 2026-01-12
area: "lambda"
crates: []
paths:
  - "infra/stacks/cloud-storage-service/docx-unzip-handler-lambda.ts"
  - "infra/stacks/document-text-extractor/document-text-extractor.ts"
severity: internal
source: enriched
---

# fix(lambda): rename infra

[#943](https://github.com/macro-inc/macro/pull/943), merged 2026-01-12.

## Symptom

_not recorded_

## Root cause

The `ZIP_LOCATION` constants for the DOCX unzip and document text extraction Lambdas still pointed to kebab-case artifact directories after their build outputs switched to snake case.

## Fix

`docx-unzip-handler-lambda.ts` reads the ZIP from `docx_unzip_handler`. `document-text-extractor.ts` reads it from `document_text_extractor`, matching the build output names.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
