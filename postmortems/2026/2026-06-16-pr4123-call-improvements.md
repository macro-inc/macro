---
pr: 4123
title: "fix(ios): call improvements"
date: 2026-06-16
area: "ios"
crates: []
paths:
  - "js/app/packages/channel/Call/CallContext.tsx"
  - "js/app/packages/channel/Call/CallSessionController.ts"
  - "js/app/packages/channel/Call/use-callkit.ts"
  - "js/app/tauri/callkit_plugin/ios/Sources/CallAudioRouteController.swift"
  - "js/app/tauri/callkit_plugin/ios/Sources/CallVideoOverlayController.swift"
  - "js/app/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
  - "js/app/tauri/callkit_plugin/ios/Sources/NativeLiveKitCallSession.swift"
severity: user-facing
source: enriched
---

# fix(ios): call improvements

[#4123](https://github.com/macro-inc/macro/pull/4123), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

The frontend call state ignored the bootstrap channel before a native snapshot was
available. Native disconnect and join paths could also leave active-call queries or
optimistic join state stale.

## Fix

`js/app/packages/channel/Call/CallContext.tsx` consults the native bootstrap channel,
and `CallSessionController.ts` clears optimistic join state during native transitions.
`use-callkit.ts` refreshes active-call queries after disconnect. The Swift audio route
and incoming call coordinators also change route and native call transitions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3957](https://github.com/macro-inc/macro/pull/3957): Also addresses native CallKit and LiveKit session stability.
