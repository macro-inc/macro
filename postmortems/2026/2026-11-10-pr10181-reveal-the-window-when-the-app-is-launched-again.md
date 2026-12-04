---
pr: 10181
title: "fix(desktop): reveal the window when the app is launched again"
date: 2026-11-10
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/desktop-cef/src/main.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop/main_window.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(desktop): reveal the window when the app is launched again

[#10181](https://github.com/macro-inc/macro/pull/10181), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Launching Macro while a copy is already running makes the new process exit inside `tauri-plugin-single-instance` before it creates a window. The running process only logged that handoff. If that process had lost its window (for example, it outlived a WindowServer restart), every relaunch exited silently and the app never opened until the old process was killed.

## Fix

- The single-instance callback now unhides the app and shows, unminimizes and focuses each startup window. A window that no longer exists is rebuilt from the startup config.
- Startup window creation moves into `src/desktop/main_window.rs`, so launch and recreation share one builder, including the navigation popup handler and the Chromium screen-capture hook. `ConfigureWindow` now takes an `AppHandle` builder so it can run after setup.
- The `src-tauri` README documents the behavior.

This is desktop-only (`cfg(desktop)`), so no iOS or Android release is needed. It does not explain why a process can survive losing its WindowServer session; that remains open.

Macro agent session: https://macro.com/app/agent/fdf1363d-b501-561c-8b1d-49a7143a836c

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
