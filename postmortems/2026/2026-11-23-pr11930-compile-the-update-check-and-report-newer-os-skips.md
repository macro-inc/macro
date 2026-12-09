---
pr: 11930
title: "fix(desktop): compile the update check and report newer-OS skips"
date: 2026-11-23
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/observability/generated/native-update.ts"
  - "apps/web/src/observability/native-update.test.ts"
  - "apps/web/src/observability/native-update.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/report.rs"
severity: user-facing
source: enriched
---

# fix(desktop): compile the update check and report newer-OS skips

[#11930](https://github.com/macro-inc/macro/pull/11930), merged 2026-11-23.

## Symptom

The desktop app failed to compile on main. A machine below the updater's minimum OS also had no reported skip outcome.

## Root cause

`desktop_update/desktop.rs` added an early `Ok(())` against an older signature while another change switched the check to `Result<bool, CheckError>`.

## Fix

The newer-OS skip returns `Ok(true)` and reports the required version. `desktop_update/report.rs` and `observability/native-update.ts` carry that outcome into telemetry.

## How it was found

The merged desktop target exposed the return-type mismatch missed by PR jobs.

## Prevention

`apps/web/src/observability/native-update.test.ts` updates outcome coverage.

## Prior art

- [#11912](https://github.com/macro-inc/macro/pull/11912): Changed the updater check's return type.
- [#11924](https://github.com/macro-inc/macro/pull/11924): Added the newer-OS skip against the previous signature.
