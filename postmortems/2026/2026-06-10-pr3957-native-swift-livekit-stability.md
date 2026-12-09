---
pr: 3957
title: "fix(ios): native swift livekit stability"
date: 2026-06-10
area: "ios"
crates: []
paths:
  - "js/app/packages/channel/Call/use-callkit.ts"
  - "js/app/tauri/callkit_plugin/ios/Sources/CallVideoOverlayController.swift"
  - "js/app/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
  - "js/app/tauri/callkit_plugin/ios/Sources/NativeLiveKitCallSession.swift"
severity: user-facing
source: enriched
---

# fix(ios): native swift livekit stability

[#3957](https://github.com/macro-inc/macro/pull/3957), merged 2026-06-10.

## Symptom

_not recorded_

## Root cause

In `use-callkit.ts`, the native call-ended callback returned without refreshing active calls if no handler was registered.

## Fix

Invalidate active call queries in that fallback. Update `CallVideoOverlayController.swift` to track pinned participants and resynchronize the strip, alongside changes to the native call coordinator and session.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
