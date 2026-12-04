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
source: backfilled
---

# fix(calls): stop the native call drawer crashing on a participant tap

[#9054](https://github.com/macro-inc/macro/pull/9054), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Touching the participant row in the native iOS call drawer closes the app,
every time. Device crash reports from the current App Store build are all
identical: `SIGABRT`, `-[__NSArrayM insertObject:atIndex:]: object cannot be
nil`, thrown from `-[UIGestureRecognizer _delayTouchesForEvent:inPhase:]`
under `-[UIWindow sendEvent:]`, with no app frames in the touch path. The
device log puts the abort 2–6 ms after touch-down on the row.

#7856 assumed the cause was tile views changing under an in-flight touch. It
never reproduced the crash, and the crash kept happening after it shipped.

## Fix

Tauri constructs iOS plugins in `Builder::build`, before `run()` enters
`UIApplicationMain`. `CallKitPlugin` built `CallVideoOverlayController` in a
stored-property default, so every view and gesture recognizer in the drawer
was created while no application existed.

Disassembling UIKitCore for the affected iOS build shows what that does. When
a recognizer is added to a view, UIKit registers it with the application and
stores the application's delayed-touch dispatcher on it. With no application,
that dispatcher is nil. When such a recognizer later delays a touch, UIKit
asks the nil dispatcher for a delayed-touch record and inserts the resulting
nil into an array, which aborts.

```
before                                    after
Builder::build                            Builder::build
  CallKitPlugin()                           CallKitPlugin()        (no UIKit)
    CallVideoOverlayController()          UIApplicationMain
      recognizers: dispatcher = nil         load(webview:)
UIApplicationMain                             CallVideoOverlayController()
touch-down on row                               recognizers: dispatcher set
  scroll view delays the touch            touch-down on row: delayed normally
  [nil delayedTouchForTouch:] -> abort
```

#7856 also removed `delaysContentTouches = false` from the row's scroll view,
so its built-in delay recognizer now delays every touch-down. That turned a
crash that could only happen while the row was still scrolling after a flick
into one on every touch.

The overlay harness never caught it because it builds the overlay after
launch. Built before `UIApplicationMain` instead, the same harness crashes on
a row tap with a frame-for-frame identical stack.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
