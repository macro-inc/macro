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
source: enriched
---

# fix(desktop): reveal the window when the app is launched again

[#10181](https://github.com/macro-inc/macro/pull/10181), merged 2026-11-10.

## Symptom

Relaunching the desktop app could appear to do nothing when its old process had lost its window.

## Root cause

The single-instance plugin exited the new process, and the existing process only logged the handoff.

## Fix

Show, unminimize, and focus existing startup windows in the callback. Share the startup builder in `src/desktop/main_window.rs` so missing windows can be rebuilt.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
