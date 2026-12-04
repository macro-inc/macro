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
source: backfilled
---

# fix(convert): send docx job updates only for jobs a client tracks

[#9566](https://github.com/macro-inc/macro/pull/9566), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Two problems behind the prod `Lambda Increased Error Count` alert on the job update Lambda (`job-update-handler-lambda-prod`).

**1. `aws.lambda.errors` ≈ `aws.lambda.invocations` (since at least Oct 20, not just Oct 28).** The successful paths aren't the ones failing. The Lambda errors on updates for job ids it doesn't track, and almost every update convert-service sends has such an id:

- Daily errors trail invocations by roughly the number of jobs the Lambda finds. For example, Oct 20 had 81,243 invocations and 81,127 errors. Over Oct 27 to Nov 4, 791,563 invocations produced 790,378 errors, a gap of 1,185, and the Lambda logged ~1,107 `Found job` lines in the same window. On Nov 4 the hourly gap is exactly the number of `pdf_preprocess` events (14:00: 1,426 − 1,416 = 10 = 5 Started + 5 Completed). Invocations that log `Found job` → `Sent data to client` → `Updated job status` succeed.
- Every failing invocation is a `docx_upload` update from convert-service that logs only `Event info` and never `Found job`. Its job id is a UUIDv7 that the producer minted itself. `docx_unzip_handler` logs `no job id found. making a new uuid` for ~99% of records, because uploads without an `UploadJob` row (imports, staged legacy-Office upgrades) still get converted to PDF. The DOCX backfill mints ids the same way. Over 8 days only 79 `docx_upload` jobs were found.
- Each Lambda request id appears exactly 3 times: the original plus the 2 default async retries, which happen only on function error. In the 18:00 UTC hour on Nov 4, 481 of 564 "Completed" jobs had 3 deliveries under 1 request id. 503 of 701 "Failed" jobs had 6 deliveries under 2 request ids: convert-service's SQS redelivery (`maxReceiveCount: 2`) times 3 Lambda attempts. That accounts for the "each delivered 4–5 times".
- The `Completed` events with `bomParts` id/path/sha `bogus` are not test data. They are a documented placeholder in `convert_service::model` (`HACK: this is needed for legacy compare...`), sent on every successful DOCX→PDF conversion (~1–2.8k events/h all day, before the incident). With `ENABLE_DOCX_TO_PDF` the client reads only `converted`. They count as errors only because their job ids are untracked. This PR leaves them alone.

**2. ~70% `Failed` / `error converting document` since 15:00 UTC Nov 4.** Confirmed: the cause is convert-service's full ephemeral disk (#9546, merged but not yet deployed to prod). No re-fix here.

- convert-service is the producer: `error converting document` appears only in `convert_service/src/process/convert.rs`. docx-unzip sends `error unzipping document`, and none of the Failed events carry it.
- `ecs.fargate.ephemeral_storage.utilized` for the only prod task (`convert-service-2a727d6`, task revision 1) was ~19.7 GiB from 06:00 to 14:00. It hit the 20,480 MiB cap in the 15:00 hour and stayed there.
- convert-service error causes by hour: zero `No space left on device` and zero LibreOffice load/save failures from 08:00 to 14:00. From the 15:00 hour on

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/9566)._

## Fix

```
before                                        after
docx-unzip (no UploadJob) ─┐                  docx-unzip (no UploadJob) ── notify_job: false ─┐
DOCX backfill ─────────────┼─ minted job_id   DOCX backfill ────────────── notify_job: false ─┼─ convert, no update
                           ▼                                                                   │
convert-service ── Completed/Failed ──▶ Lambda   docx-unzip (UploadJob) ── notify_job: true ── convert ── update ──▶ Lambda
                      job not found → error → 2 async retries
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/docx_unzip_handler/src/service/document/process_document/tests.rs`

## Prior art

_not recorded_
