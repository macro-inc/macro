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
source: backfilled
---

# fix(convert): treat a missing job folder as cleaned up

[#7885](https://github.com/macro-inc/macro/pull/7885), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

- #7594 (merged 10-06) has the upload finalizer enqueue legacy Office upgrades. Their `from_key` is a versioned key with no extension, `{owner}/{document_id}/{version_id}`, and the file types travel in new `from_file_type` / `to_file_type` fields.
- convert-service deploys have been disabled since #5733 (08-18); it is the only service with `deploy_enabled: false`. Prod has run a single task definition (`convert-service-2528de88`, rev 1) for the whole window, and its log line numbers match the 08-18 code.
- That build ignores the new fields and takes the text after the last `.` as the extension. For an owner such as `macro|user@example.com`, the "extension" becomes `com/<doc>/<version>`. The conversion fails before the job folder exists, so the cleanup then logs ENOENT.
- `main` already resolves the type correctly (`resolve_file_type`).

## Fix

Every failed convert job logs a second, spurious ERROR: `unable to cleanup folder: … No such file or directory`. This PR makes the job-folder removal treat `NotFound` as success (`remove_job_folder`; `cleanup_folder` keeps the `disable_cleanup` gate and delegates to it). It also removes the duplicate cleanup inside `run_lok_conversion`, so `process_message` is the only code that owns the job folder.

**This PR does not stop the "`… is not a supported model_file_type::FileType`" errors.** Those come from deploy skew, and `main` already handles them; see "Root cause" below. Stopping them requires deploying convert-service, which this PR does not do.

## How it was found

_not recorded_

## Prevention

- `cargo test -p convert_service`, both with default features and with `--all-features` (what CI's nextest uses): 14 passed, plus the 6 LibreOffice tests that are `#[ignore]` by design. The `job_cleanup` tests cover three cases: a populated folder is removed, a missing folder is OK, and other I/O errors still surface.
- The tests call `remove_job_folder` directly because `--all-features` enables `disable_cleanup`, which makes `cleanup_folder` a no-op. The first revision of this PR tested `cleanup_folder` and failed in CI for that reason.
- With the old removal code, the missing-folder test fails with `No such file or directory (os error 2)`, which is the prod error.
- `just check` passes. `cargo clippy -p convert_service --all-targets --all-features` reports no warnings.


<div><a href="https://cursor.com/agents/bc-ce4318b2-3bb4-5733-8184-90bb3c1d4238?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ce4318b2-3bb4-5733-8184-90bb3c1d4238&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
