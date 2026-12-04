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
source: enriched
---

# fix(notifications): open macOS alerts at their destination

[#8319](https://github.com/macro-inc/macro/pull/8319), merged 2026-10-20.

## Symptom

Clicking a delivered macOS notification did not open the associated message or document.

## Root cause

The native request did not retain its navigation ID and there was no retained response delegate to route a click.

## Fix

The macOS handler carries the notification ID through a retained delegate and brings the main window forward on clicks. `PushNotification.tsx` and the native navigation bridge reuse the startup buffer to route the pending tap.

## How it was found

_not recorded_

## Prevention

`apps/web/tauri/src-tauri/src/macos_notification_permission/test.rs` and the web Tauri `PushNotification.test.tsx`, `navigation.test.ts`, and `notification.test.ts` cover notification handling and buffered taps.

## Prior art

- [#7978](https://github.com/macro-inc/macro/pull/7978): Restored native macOS notification delivery before click handling was added.
