---
pr: 7978
title: "fix(desktop): restore macOS notification delivery"
date: 2026-10-14
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/AppProviders.tsx"
  - "apps/web/src/lib/tauri/notification.test.ts"
  - "apps/web/src/lib/tauri/notification.ts"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission/test.rs"
severity: user-facing
source: enriched
---

# fix(desktop): restore macOS notification delivery

[#7978](https://github.com/macro-inc/macro/pull/7978), merged 2026-10-14.

## Symptom

macOS desktop notifications could be silently dropped.

## Root cause

The app requested permission using UserNotifications but still delivered desktop alerts through the legacy sender.

## Fix

Add `send_macos_notification` to the native Tauri app and use it from `lib/tauri/notification.ts`. Show a native-update prompt once when the command is unavailable.

## How it was found

_not recorded_

## Prevention

`lib/tauri/notification.test.ts` covers adapter routing and the update-required error. `src-tauri/src/macos_notification_permission/test.rs` adds native notification coverage.

## Prior art

- [#7532](https://github.com/macro-inc/macro/pull/7532): Previously changed desktop notification preferences and bundle update behavior.
