---
pr: 9208
title: "fix(calls): share a screen or window from the macOS app"
date: 2026-11-02
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/ScreenSourcePicker.tsx"
  - "apps/web/src/features/channel/Call/desktop-screen-capture.ts"
  - "apps/web/src/features/channel/Call/screen-share-error.ts"
  - "apps/web/src/features/channel/Call/screen-share.ts"
  - "apps/web/src/features/channel/Call/tests/screen-share.test.ts"
  - "apps/web/src/features/channel/Call/tests/screen-source-picker.test.tsx"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/Cargo.lock"
  - "apps/web/tauri/desktop-cef/Cargo.toml"
  - "apps/web/tauri/desktop-cef/src/main.rs"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/screen_capture.rs"
  - "docs/agent-guide/calls.md"
  - "flake.lock"
  - "flake.nix"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: backfilled
---

# fix(calls): share a screen or window from the macOS app

[#9208](https://github.com/macro-inc/macro/pull/9208), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Screen sharing in calls does nothing in the macOS desktop app. The app runs
Chromium (CEF) in Alloy style. Alloy has no desktop media picker, and the
CEF Tauri fork deliberately refuses every `getDisplayMedia()` request there,
so `setScreenShareEnabled(true)` rejects and the failure only reaches the
console.

## Fix

```
Screen share click
  └─ list_screen_capture_sources (CoreGraphics: displays + on-screen windows)
       ├─ command missing (web, Linux/Windows, older native) → browser picker, as before
       └─ Macro "Share your screen" picker
            └─ allow_screen_capture  (arms a one-shot grant, 10 s)
                 └─ getUserMedia({ chromeMediaSource: 'desktop', chromeMediaSourceId })
                      └─ CEF media request ─ on_desktop_capture_request → take grant
                           └─ publishTrack(track, { source: ScreenShare })
```

A page can't capture the desktop on its own: the fork only grants desktop
capture when the app's hook says yes, and the hook consumes a grant that's
armed only after the user picks a source in Macro's picker.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/screen-share.test.ts`
- `apps/web/src/features/channel/Call/tests/screen-source-picker.test.tsx`

## Prior art

_not recorded_
