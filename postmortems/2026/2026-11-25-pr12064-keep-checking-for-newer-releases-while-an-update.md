---
pr: 12064
title: "fix(desktop): keep checking for newer releases while an update is ready"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/download.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/desktop/test.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/state.rs"
  - "apps/web/tauri/src-tauri/src/desktop_update/state/test.rs"
severity: user-facing
source: enriched
---

# fix(desktop): keep checking for newer releases while an update is ready

[#12064](https://github.com/macro-inc/macro/pull/12064), merged 2026-11-25.

## Symptom

A desktop user could receive successive update notices and restart several times to
install releases already available when they first restarted.

## Root cause

 `State::begin_check` refused update checks while an earlier installer was ready.
Long-running processes therefore kept a stale ready release until restart.

## Fix

`apps/web/tauri/src-tauri/src/desktop_update/desktop.rs` checks for newer releases while
keeping the existing installer ready. `desktop/download.rs` stages and verifies the
replacement before adopting it under the update state lock.

## How it was found

Update telemetry showed an older ready download surviving newer releases, followed by
three prompts and restarts in about a minute.

## Prevention

`apps/web/tauri/src-tauri/src/desktop_update/desktop/test.rs` covers replacing a ready
update with a newer download. `state/test.rs` updates the ready-state checks.

## Prior art

None found.
