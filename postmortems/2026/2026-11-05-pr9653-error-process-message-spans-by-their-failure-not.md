---
pr: 9653
title: "fix(convert): error process_message spans by their failure, not cleanup"
date: 2026-11-05
area: "convert"
crates:
  - "convert_service"
paths:
  - "Cargo.lock"
  - "deny.toml"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/Cargo.toml"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/test.rs"
severity: user-facing
source: backfilled
---

# fix(convert): error process_message spans by their failure, not cleanup

[#9653](https://github.com/macro-inc/macro/pull/9653), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Nearly all of convert-service's internal span errors are `process_message` spans whose only error event is `unable to cleanup folder: unable to remove directory, caused by No such file or directory (os error 2)`. These errors tripped the internal-span-error monitor during a large batch of conversions.

The spans come from an old build. Their log line numbers (`spawned child` at 177, `non-zero status code` at 268) match the code between #5594 and #7594. In that build, `cleanup_folder` is `remove_dir_all(job_id).context(...)?`, with no handling for a missing folder. Most of the erroring spans are jobs that fail within about 200µs, before the job folder is created: on extensionless versioned keys, that build can't resolve the file type. Cleanup then hits ENOENT, logs at error level, and that log is what errors the span (`with_error_events_to_status(true)` in `macro_entrypoint`).

`main` already treats a missing folder as cleaned up (#7885). But on `main`, those early failures (S3 fetch, file type resolution, unsupported conversions) log nothing at error level inside the span, so the span would stay unerrored once the cleanup noise is gone.

## Fix

- `process_message` is now `#[instrument(err(Debug))]`, so a returned failure errors its span with the full error chain. Cleanup of a missing folder stays a no-op; any other cleanup failure still logs an error and errors the span. Conversions whose LibreOffice child exits non-zero still error the span, now also through the returned error.
- New `process_message_span` test drives `process_message` on a job that fails before creating its folder. It exports spans through the same error-to-status mapping the service uses and asserts two things: the span is errored by the conversion failure, and there is no `unable to cleanup folder` event. The test fails if `err` is dropped or if the old ENOENT-erroring cleanup comes back.
- `AGENTS.md` gotcha: error-level logs inside `process_message` count toward the span error monitor.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
