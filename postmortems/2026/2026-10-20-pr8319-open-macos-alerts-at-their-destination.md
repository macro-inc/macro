---
pr: 8319
title: "fix(notifications): open macOS alerts at their destination"
date: 2026-10-20
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/notifications/notification-platform.ts"
  - "apps/web/src/features/notifications/tests/notification-platform.test.ts"
  - "apps/web/src/lib/tauri/PushNotification.test.tsx"
  - "apps/web/src/lib/tauri/navigation.test.ts"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "apps/web/src/lib/tauri/notification.test.ts"
  - "apps/web/src/lib/tauri/notification.ts"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission/activation.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission/test.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): open macOS alerts at their destination

[#8319](https://github.com/macro-inc/macro/pull/8319), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

macOS notifications appeared, but clicking them did not open the relevant message or document because delivery had no response handler or retained destination.

## Fix

- Preserve each notification's ID in the native request and install a retained UserNotifications response delegate before launch.
- Restore and focus Macro on clicks, then route through the existing startup buffer and pending notification navigation. Receiving or dismissing an alert does not navigate.
- Preserve the existing iOS and Android push handlers, with regression coverage for foreground, background, and buffered startup taps.
- Update desktop notification and release guidance.
- Increment Android versionCode from 5 to 6 for the mandatory shared-native-file gate, keeping both mobile minimum build floors unchanged. The mobile contracts are unchanged, so the PR uses the documented `skip-ios-update` and `skip-android-update` labels.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/tests/notification-platform.test.ts`
- `apps/web/src/lib/tauri/PushNotification.test.tsx`
- `apps/web/src/lib/tauri/navigation.test.ts`
- `apps/web/src/lib/tauri/notification.test.ts`

## Prior art

_not recorded_
