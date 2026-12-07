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
source: enriched
---

# fix(ios): harden call leaving

[#5801](https://github.com/macro-inc/macro/pull/5801), merged 2026-08-21.

## Symptom

On iOS, tapping Leave could fail to dismiss the call drawer, and the system call UI could stay active after the call ended.

## Root cause

The coordinator's active UUIDs, the native media room, and the JavaScript mirror could diverge during overlapping ring, start, and leave events. Teardown depended on identifiers that those races could overwrite or clear.

## Fix

`IncomingCallCoordinator.swift` and `CallKitPlugin.swift` use the existing media session when reconciling call teardown. `CallSessionController.ts`, `use-call.ts`, and `use-callkit.ts` reconcile captured state after leave and allow a later retry, while `LivekitJsCallController.ts` scopes disconnect cleanup to its original session.

## How it was found

A report described the system call screen remaining active after the server archived the call.

## Prevention

No new regression test added.

## Prior art

None found.
