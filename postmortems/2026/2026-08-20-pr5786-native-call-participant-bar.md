---
pr: 5786
title: "fix(ios): native call participant bar"
date: 2026-08-20
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallVideoOverlayController.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/NativeLiveKitCallSession.swift"
severity: user-facing
source: enriched
---

# fix(ios): native call participant bar

[#5786](https://github.com/macro-inc/macro/pull/5786), merged 2026-08-20.

## Symptom

_not recorded_

## Root cause

The native call session could republish participant state even when display names or
video participant state had not changed.

## Fix

`apps/web/tauri/callkit_plugin/ios/Sources/CallVideoOverlayController.swift` updates the
participant overlay and makes its participant model equatable.
`NativeLiveKitCallSession.swift` tracks the last published participants and primary
participant, and skips redundant name updates.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
