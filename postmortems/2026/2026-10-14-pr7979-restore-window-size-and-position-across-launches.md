---
pr: 7979
title: "fix(desktop): restore window size and position across launches"
date: 2026-10-14
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/window_state.rs"
severity: user-facing
source: enriched
---

# fix(desktop): restore window size and position across launches

[#7979](https://github.com/macro-inc/macro/pull/7979), merged 2026-10-14.

## Symptom

The desktop app reopened at the default window size and an OS-selected position.

## Root cause

Desktop window geometry was not persisted. The updater restart path also bypasses the plugin's normal exit save event.

## Fix

Register the desktop window-state plugin in `apps/web/tauri/src-tauri/src/window_state.rs` and save on `ExitRequested`. Restore size, position, maximized state, and fullscreen state on launch.

## How it was found

A user reported that the app reopened in a small window at an unexpected position.

## Prevention

No new regression test added.

## Prior art

None found.
