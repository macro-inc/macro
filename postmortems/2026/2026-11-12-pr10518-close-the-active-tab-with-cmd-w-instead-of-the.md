---
pr: 10518
title: "fix(desktop): close the active tab with Cmd+W instead of the window"
date: 2026-11-12
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/components/app/tab-layout/close-tab-shortcut.ts"
  - "apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/capabilities/desktop.json"
  - "apps/web/tauri/src-tauri/src/desktop.rs"
  - "apps/web/tauri/src-tauri/src/desktop/app_menu.rs"
  - "apps/web/tauri/src-tauri/src/desktop/main_window.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(desktop): close the active tab with Cmd+W instead of the window

[#10518](https://github.com/macro-inc/macro/pull/10518), merged 2026-11-12.

## Symptom

On macOS, Cmd+W closed the desktop window instead of the active tab.

## Root cause

Tauri's default native Close Window menu item consumed Cmd+W before the web hotkeys received it.

## Fix

Install a native Close Tab command and emit the event to the focused Tauri window. Handle it in `close-tab-shortcut.ts` by closing the active tab, or the window when no other tab remains.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts` for the tab-versus-window action.

## Prior art

None found.
