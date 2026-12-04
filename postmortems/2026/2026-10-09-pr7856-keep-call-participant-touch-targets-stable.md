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
source: backfilled
---

# fix(ios): keep call participant touch targets stable

[#7856](https://github.com/macro-inc/macro/pull/7856), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The native iOS call row removed touchable participant tiles as the primary speaker changed. The reported crash occurred in UIKit's delayed-touch handling (`NSInvalidArgumentException` in `_delayTouchesForEvent:`), making tile lifetime during gestures a suspected cause.

Make the persistent scroll view own row touches and render participants as noninteractive tiles. Keep the primary excluded from the row, apply primary and membership changes together after interaction settles, and preserve a surviving participant's scroll position. Taps select the identity captured at touch-down only if it is still present.

Includes a repeatable native test harness using the production overlay and LiveKit SDK.

## How it was found

_not recorded_

## Prevention

- Seven native tests passed on the iPhone Air simulator (iOS 26.2), covering hit targets, scroll anchoring, tapping, and speaker/departure changes during gestures.
- The same gesture stress test detects primary/row inconsistencies with the original overlay and passes with this change.
- Native layout inspected; `just check` and `git diff --check` passed.
- The original SIGABRT was not reproduced in the simulator. Physical-iPhone validation during a live call is still needed.

## Prior art

_not recorded_
