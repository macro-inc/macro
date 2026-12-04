---
pr: 8524
title: "fix(desktop): respect browser zoom hotkeys"
date: 2026-10-22
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "apps/web/src/lib/tauri/zoom.test.ts"
  - "apps/web/src/lib/tauri/zoom.ts"
  - "apps/web/tauri/src-tauri/capabilities/desktop.json"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(desktop): respect browser zoom hotkeys

[#8524](https://github.com/macro-inc/macro/pull/8524), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

`Cmd`/`Ctrl` with `+`, `-` and `0` did nothing in the desktop app. Nothing
underneath provides them: wry's `zoomHotkeysEnabled` is documented
"macOS / Linux / Android / iOS: Unsupported" and only reaches WebView2, and
Tauri's default menu has an Edit and a View submenu with no zoom items. So the
keys fell through to the webview and were dropped.

## Fix

- `apps/web/src/lib/tauri/zoom.ts` steps the webview's zoom through Chrome's
  stops (0.5 → 2) and resets to 100%, persisting the factor in `localStorage`
  through `makePersistedState`. It re-applies on launch because the webview
  always starts at 100%. Bindings are `Cmd+=`, `Cmd+Shift+=` (the `+` a keyboard
  actually sends), keypad `Cmd++`, `Cmd+-` and `Cmd+0`; the hotkey system
  already maps `cmd` to Ctrl off a Mac.
- `RootFrame` registers them rather than `GlobalShortcuts`, so zoom also works
  on the pages that render without app chrome (login, booking, meetings). They
  surface in the command menu as Zoom in / Zoom out / Actual size, and Actual
  size hides itself at 100%.
- A new `capabilities/desktop.json`, scoped to macOS, Windows and Linux, grants
  `core:webview:allow-set-webview-zoom`. `set_webview_zoom` is not part of
  `core:default`, so without it the call fails at runtime — this needs a rebuilt
  desktop app, not just a bundle update. It is a separate file rather than a
  line in `default.json` because both native gates hash every path under
  `tauri/` that doesn't name a platform, and editing `default.json` demanded an
  App Store release for a `cfg(desktop)` command. With the move, the iOS and
  Android native tree hashes match `main` exactly.
- `zoom.test.ts` drives real keydown events through the hotkey root: each
  binding, the floor at 0.5, restore across a relaunch, and that a browser build
  leaves the keys alone.
- Fig and PSD keep their own canvas zoom. They listen on `window` with capture
  and `stopPropagation`, which runs ahead of the hotkey root's document
  listener.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/tauri/zoom.test.ts`

## Prior art

_not recorded_
