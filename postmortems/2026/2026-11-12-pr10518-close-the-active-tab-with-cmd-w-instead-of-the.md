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
source: backfilled
---

# fix(desktop): close the active tab with Cmd+W instead of the window

[#10518](https://github.com/macro-inc/macro/pull/10518), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In the macOS desktop app, Cmd+W closed the whole window, which quit the
app. It did not close the current desktop tab. Tauri's default macOS menu binds
Cmd+W to a native **Close Window** item. The menu takes the key before the
page's hotkeys see it, so the tab strip could only use Shift+Cmd+W. Both macOS
builds use that default menu: the WKWebView build and the Chromium (CEF) build
that ships.

## Fix

```
Cmd+W ─▶ File > Close Tab (native menu item, no window close)
          ├─ focused Tauri window ─▶ emit `desktop-close-tab` to that window
          │                           └─▶ useCloseTabShortcut
          │                                ├─ more than one tab ─▶ tabManager.closeTab(active)
          │                                └─ last tab / tabs off ─▶ window.close()
          └─ key window not a Tauri window (sign-in popup, Web Inspector)
                                       ─▶ performClose: natively
```

On the last tab, Cmd+W closes the window, as Safari and Chrome do. The tab
model still never removes its last tab, so that tab is restored on the next
launch. With one window, the app then quits as it does today. Shift+Cmd+W keeps
its existing behavior: it closes the active tab and never closes the window.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts`

## Prior art

_not recorded_
