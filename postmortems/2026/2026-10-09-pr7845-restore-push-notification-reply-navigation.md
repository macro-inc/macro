---
pr: 7845
title: "fix(ios): restore push notification reply navigation"
date: 2026-10-09
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/lib/tauri/PushNotification.test.tsx"
  - "apps/web/src/lib/tauri/PushNotification.tsx"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tests/native/ios/README.md"
  - "docs/AGENT_GUIDE/channels.md"
severity: user-facing
source: backfilled
---

# fix(ios): restore push notification reply navigation

[#7845](https://github.com/macro-inc/macro/pull/7845), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- Native iPhone 17 / iOS 26.4.1 simulator: injected a push with an existing dev thread-reply notification ID and verified the exact reply was visible from a foreground banner, Notification Center with the app backgrounded, and Notification Center after terminating the app. Notification Center checks used swipe-to-open; verified the new process received the native response and retained the reply and parent IDs in its route.
- 28 existing focused notification/navigation tests passed after removing `PushNotification.test.tsx`.
- 31 native Rust tests and 15 iOS configuration/smoke assertion tests passed.
- `bun run check`, native `cargo fmt --check`, `git diff --check`, and `just check` passed.

The delegate fix requires a new native iOS build. Simulator push injection does not verify real APNs transport; physical-device delivery remains a release check.

## Prior art

_not recorded_
