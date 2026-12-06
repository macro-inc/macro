---
pr: 9566
title: "fix(convert): send docx job updates only for jobs a client tracks"
date: 2026-11-05
area: "convert"
crates:
  - "convert_service"
  - "document_upload_finalizer_handler"
  - "docx_unzip_handler"
  - "model"
paths:
  - "crates/model/src/convert.rs"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/src/api/backfill/backfill_docx.rs"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/test.rs"
  - "services/document_upload_finalizer_handler/src/outbound.rs"
  - "services/docx_unzip_handler/src/service/document/process_document.rs"
  - "services/docx_unzip_handler/src/service/document/process_document/tests.rs"
severity: user-facing
source: enriched
---

# fix(convert): send docx job updates only for jobs a client tracks

[#9566](https://github.com/macro-inc/macro/pull/9566), merged 2026-11-05.

## Symptom

The job update Lambda reported errors for nearly all invocations from background conversion traffic.

## Root cause

DOCX conversion producers could mint an ID without registering a client job. `convert.rs` still sent terminal updates to the Lambda, which rejected and retried unknown IDs.

## Fix

`ConvertQueueMessage` carries a `notify_job` flag. `services/convert_service/src/process/convert.rs` gates outcome notifications on it, and background producers set it to false.

## How it was found

A production Lambda error alert and invocation logs showed errors tracking invocations except for known job updates.

## Prevention

`services/convert_service/src/process/test.rs` and `services/docx_unzip_handler/src/service/document/process_document/tests.rs` cover job update selection.

## Prior art

- [#5594](https://github.com/macro-inc/macro/pull/5594): Earlier change to DOCX job-notification eligibility.
