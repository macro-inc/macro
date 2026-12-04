---
pr: 8577
title: "fix(desktop): allow camera and microphone in the macOS app"
date: 2026-10-22
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/desktop-cef/entitlements.plist"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/icons/macos/Info.plist"
  - "apps/web/tauri/src-tauri/icons/macos/regenerate.sh"
severity: user-facing
source: backfilled
---

# fix(desktop): allow camera and microphone in the macOS app

[#8577](https://github.com/macro-inc/macro/pull/8577), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Video calls don't work in the macOS desktop app. macOS refuses camera and microphone capture for two reasons:

- The macOS `Info.plist` has no `NSCameraUsageDescription` or `NSMicrophoneUsageDescription`, and macOS denies capture to an app that doesn't declare them.
- The DMG is signed with the hardened runtime (`--options runtime`), and `desktop-cef/entitlements.plist` grants only the JIT and library-validation entitlements, not `com.apple.security.device.camera` or `com.apple.security.device.audio-input`.

The webview is not the problem: `tauri-runtime-cef`'s permission handler grants camera and microphone to the page.

## Fix

- `desktop-cef/entitlements.plist`: add the camera and audio-input entitlements. The Nix DMG signing step already applies this file to the app, including through `write_app_entitlements` for Developer ID builds.
- `src-tauri/icons/macos/Info.plist`: add both usage descriptions. Dictation also uses the microphone, so its description names both calls and dictation.
- `icons/macos/regenerate.sh`: stop copying actool's partial `Info.plist` over the real one. The plist now holds hand-written keys (usage descriptions, `NSUserActivityTypes`) that regenerating the icon would have erased.
- Docs: `desktop-cef/AGENTS.md` and `src-tauri/README.md`.

Takes effect only in a rebuilt macOS release; a frontend bundle update does not apply it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
