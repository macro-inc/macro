---
pr: 7885
title: "fix(convert): treat a missing job folder as cleaned up"
date: 2026-10-11
area: "convert"
crates:
  - "convert_service"
paths:
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/test.rs"
  - "services/convert_service/src/utils.rs"
severity: user-facing
source: enriched
---

# fix(convert): treat a missing job folder as cleaned up

[#7885](https://github.com/macro-inc/macro/pull/7885), merged 2026-10-11.

## Symptom

Every failed conversion could log a second cleanup error reporting that the job folder did not exist.

## Root cause

`run_lok_conversion` and the outer `process_message` path could both clean up the folder. The removal path treated `NotFound` as an error.

## Fix

`convert.rs` leaves job-folder ownership with `process_message`. `remove_job_folder` treats `NotFound` as success, and `cleanup_folder` retains its cleanup feature gate.

## How it was found

Production logs paired 17,559 process failures with 17,559 missing-folder cleanup errors over the examined period.

## Prevention

`services/convert_service/src/process/test.rs` adds direct `remove_job_folder` coverage under `job_cleanup`.

## Prior art

None found.
