---
pr: 9546
title: "fix(convert): keep LibreOffice scratch files from filling the task disk"
date: 2026-11-04
area: "convert"
crates:
  - "convert_service"
paths:
  - "infra/stacks/convert-service/index.ts"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/src/api/convert.rs"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/mod.rs"
  - "services/convert_service/src/process/test.rs"
severity: user-facing
source: backfilled
---

# fix(convert): keep LibreOffice scratch files from filling the task disk

[#9546](https://github.com/macro-inc/macro/pull/9546), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Since about 15:25 UTC on 2026-11-04, prod convert-service has failed most conversions with LibreOffice errors (`loadComponentFromURL returned an empty reference`, `Failed to save document`), then `conversion timed out` from 16:30.

**Root cause: the Fargate task's 20 GiB ephemeral disk is full, and a convert-service leak filled it.** The trigger is infrastructure (disk exhaustion), but no infrastructure, deploy or dependency change caused it. The cause is in this service's code: LibreOffice scratch files from killed or crashed conversion children are never deleted.

Evidence (Datadog logs and metrics for the prod task):

- From the 15:00 UTC hour on, the same task logs `No space left on device (os error 28)` when writing a job's input file or creating its folder: 167 times in the 15:00 hour, 330 times in the 16:00 hour, and none earlier that day. Those errors run alongside the LibreOffice load and save failures, which come from LibreOffice being unable to write its own temp and output files.
- `ecs.fargate.ephemeral_storage.utilized` for the task was about 6 GiB at its start on Nov 2 and 19.7 GiB by 00:00 on Nov 4. It reached the 20,480 MiB reservation at 15:00 and stayed there.
- This is the third time this has happened. The previous two tasks filled the same way: one reached the limit on Oct 24 before it was replaced, and the other reached it on Oct 29 and logged about 63k `ENOSPC` errors before its replacement on Oct 30.
- Disk usage grows in bursts that line up with conversion children killed at their timeout or exiting without a LibreOffice error. All 8 half-hour windows on this task with more than 200 MiB of growth contain such exits. The largest, +9.5 GiB between 21:30 and 22:30 on Nov 3, covers 40 timeouts and 24 child exits without an error.
- Reproduced locally with LibreOffice 24.2. SIGKILLing a DOCX-to-PDF export mid-run leaves `/tmp/lu*.tmp` holding about the input's size. On `main`, every successful conversion also leaves two `lu*.tmp` directories, because the child ends with `_exit` and skips LibreOffice's teardown, the only code that deletes them. The new test fails on `main` with four leftover directories after two conversions.

Other observations from the incident:

- The prod image predates Oct 6. Its log lines (`convert.rs:210` "unable to convert", `convert.rs:268` non-zero status) match the Aug 13 revision, not `main`. The `unable to cleanup folder: No such file or directory` at `convert.rs:71` after every failure is that build's double cleanup. #7885 already fixed it on `main`: `remove_job_folder` treats a missing folder as cleaned up, and the `job_cleanup` tests cover it. This PR needs no change there.
- Retries were already bounded. Since 15:00, 2,008 jobs arrived, each as a single SQS message: 1,019 were received once, 989 twice, and none three times. The retry came about 30 s after the first attempt (the default visibility timeout). The redrive policy (`maxReceiveCount: 2`) moved the rest to the DLQ.

## Fix

```
before                                     after
/tmp/lu*.tmp          <- LibreOffice       /app/<job_id>/IN.docx
/app/<job_id>/IN.docx                      /app/<job_id>/OUT.pdf
/app/<job_id>/OUT.pdf                      /app/<job_id>/lu*.tmp  <- child TMPDIR

cleanup_folder(job_id) removes only        cleanup_folder(job_id) removes all of it,
the job folder; a killed or crashed        including after SIGKILL, a crash or `_exit`
child's /tmp scratch stays until the
task is replaced
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
