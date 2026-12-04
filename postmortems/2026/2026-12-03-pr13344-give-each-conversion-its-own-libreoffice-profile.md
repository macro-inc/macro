---
pr: 13344
title: "fix(convert): give each conversion its own LibreOffice profile"
date: 2026-12-03
area: "convert"
crates:
  - "convert_service"
paths:
  - "Cargo.lock"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/Cargo.toml"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/mod.rs"
  - "services/convert_service/src/process/test.rs"
  - "services/convert_service/src/process/wait_sites.rs"
severity: user-facing
source: backfilled
---

# fix(convert): give each conversion its own LibreOffice profile

[#13344](https://github.com/macro-inc/macro/pull/13344), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

About 1 in 130 Word conversions failed because LibreOffice crashed while starting, before it read the file. The worker converts up to five messages at once, and every conversion child initialized LibreOfficeKit without a profile, so they all shared the default one; children that started together crashed while initializing it (`DeploymentException`, "Unspecified Application Error" on stderr). The crash rate rose with the number of conversions starting at the same moment on a task, from almost none for one alone to about one in five when five started together. A crashed message waited five minutes for its one retry, and failed for good when the retry crashed too.

A second group of conversions hangs until the timeout, and nothing recorded where: the child logged only that it started, and the parent only that it killed it.

## Fix

Each conversion child points `UserInstallation` at a profile inside its own job folder before it initializes LibreOfficeKit. The folder is already removed after every job, so the profile goes with it, as the scratch files do since `TMPDIR` points there. Five conversions at a time on the service's runtime image crashed 16 times in 300 with a shared profile and none in 300 with a profile each. A fresh profile adds a few hundred milliseconds to each conversion's start, which `init_ms` will show under real load; copying a prepared profile into the job folder is the fallback if that grows.

The child now logs each step at info with its duration (`lok initialized` with `init_ms`, `document loaded` with `load_ms`, `document saved` with `save_ms`). On a timeout, the `conversion timed out` log carries `wait_sites`: the child's threads grouped by name, kernel wait channel and the system call each is blocked in, read from `/proc` before the child is killed. A damaged `.docx` that hangs locally logs `configmgrWriter wchan=futex_wait_queue syscall=202 x1, lo_startmain wchan=futex_wait_queue syscall=202 x1, …`. The system call stands in for the kernel stack, which needs `CAP_SYS_ADMIN`, and for the wait channel on older kernels where it reads `0` for sleeping threads. The child logs rather than opening spans because a forked child has no span exporter thread; its log lines reach stdout like the existing `child process: initializing lok`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
