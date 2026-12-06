---
pr: 9054
title: "fix(calls): stop the native call drawer crashing on a participant tap"
date: 2026-10-30
area: "calls"
crates:
  - "web"
paths:
  - ".agents/rules/native/ios-plugins.md"
  - "apps/web/min-native-build.json"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallKitPlugin.swift"
  - "apps/web/tauri/src-tauri/gen/apple/NotificationServiceExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/ShareExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
severity: user-facing
source: enriched
---

# fix(calls): stop the native call drawer crashing on a participant tap

[#9054](https://github.com/macro-inc/macro/pull/9054), merged 2026-10-30.

## Symptom

Touching a participant row in the native iOS call drawer crashed the app.

## Root cause

In `CallKitPlugin.swift`, the overlay controller was constructed before `UIApplicationMain`. Its gesture recognizers registered before the application could supply a delayed-touch dispatcher.

## Fix

Create `CallVideoOverlayController` in `load(webview:)`, after application startup. Update the iOS release build metadata.

## How it was found

Device crash logs showed a UIKit delayed-touch abort immediately after touch-down.

## Prevention

Add the UIKit initialization rule to `.agents/rules/native/ios-plugins.md`.

## Prior art

- [#7856](https://github.com/macro-inc/macro/pull/7856): Earlier attempt to address the same native call drawer crash.
