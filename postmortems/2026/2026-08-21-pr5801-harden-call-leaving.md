---
pr: 5801
title: "fix(ios): harden call leaving"
date: 2026-08-21
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallSessionController.ts"
  - "apps/web/src/features/channel/Call/LivekitJsCallController.ts"
  - "apps/web/src/features/channel/Call/use-call.ts"
  - "apps/web/src/features/channel/Call/use-callkit.ts"
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/callkit_plugin/ios/Sources/CallKitPlugin.swift"
  - "apps/web/tauri/callkit_plugin/ios/Sources/IncomingCallCoordinator.swift"
severity: user-facing
source: backfilled
---

# fix(ios): harden call leaving

[#5801](https://github.com/macro-inc/macro/pull/5801), merged 2026-08-21.

## Symptom

- Tapping Leave does nothing; the native call drawer never dismisses.
- The system CallKit call screen stays active after a call has ended — in one report, ~3 hours after the server had archived the call

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
