---
pr: 7856
title: "fix(ios): keep call participant touch targets stable"
date: 2026-10-09
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallVideoOverlayController.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/ParticipantStripScrollView.swift"
  - "apps/web/tauri/callkit_plugin/ios/Tests/OverlayHarness/HarnessApp.swift"
  - "apps/web/tauri/callkit_plugin/ios/Tests/OverlayHarness/OverlayGestureTests.swift"
  - "apps/web/tauri/callkit_plugin/ios/Tests/OverlayHarness/ParticipantStripTests.swift"
  - "apps/web/tauri/callkit_plugin/ios/Tests/OverlayHarness/project.yml"
  - "apps/web/tauri/callkit_plugin/ios/Tests/OverlayHarness/run-tests.sh"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(ios): keep call participant touch targets stable

[#7856](https://github.com/macro-inc/macro/pull/7856), merged 2026-10-09.

## Symptom

A native iOS call overlay crash was reported in UIKit's delayed-touch handling.

## Root cause

_not recorded_

## Fix

`CallVideoOverlayController.swift` applies primary and membership changes together after interaction settles. `ParticipantStripScrollView.swift` owns touch handling across tile changes and selects only a surviving participant captured at touch-down.

## How it was found

The reported exception was `NSInvalidArgumentException` in `_delayTouchesForEvent:`.

## Prevention

`callkit_plugin/ios/Tests/OverlayHarness/` adds native coverage for hit targets, scroll anchoring, and participant changes during gestures.

## Prior art

- [#5786](https://github.com/macro-inc/macro/pull/5786): Added the native call participant bar whose touch handling changed.
