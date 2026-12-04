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
source: backfilled
---

# fix(desktop): compile the update check and report newer-OS skips

[#11930](https://github.com/macro-inc/macro/pull/11930), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

`main`'s desktop app doesn't compile. #11912 changed the native update
`check()` to return `Result<bool, CheckError>`; #11924, branched before it
merged, added an early `return Ok(());` for releases built for a newer macOS.
Each passed CI alone because no pull request job compiles
`apps/web/tauri/src-tauri` for a desktop target, and the text merged cleanly.

Task: https://macro.com/app/task/01a20a02-e3d9-7b0b-b976-62a4d7db6c64

## Fix

- `desktop_update/desktop.rs`: the skip returns `Ok(true)`. The feed was read,
  so the check counts as a success and resets the consecutive-failure count.
- `desktop_update/report.rs`: a new `needs_newer_os` outcome carrying
  `target_version` and the feed's `minimum_system_version`, reported before
  the updater goes idle. Without it a Mac below the minimum reports nothing
  and looks like it never checked.
- `observability/native-update.ts`: the outcome becomes a
  `native.update.check` span and a `native_update_outcome` event with
  `native_update_target_version` and `native_update_minimum_system_version`;
  the generated wire types are regenerated from Rust.
- README update-telemetry section lists the new outcome.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/observability/native-update.test.ts`

## Prior art

_not recorded_
