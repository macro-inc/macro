---
pr: 7532
title: "fix(desktop): honor notification preferences and stabilize bundle updates"
date: 2026-10-07
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications/components/PlatformNotificationProvider.tsx"
  - "apps/web/src/features/settings/Notifications.tsx"
  - "apps/web/src/lib/tauri/notification.ts"
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/asset_service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/asset_service/test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/models.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/network_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/persistence_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/rollback_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/fs.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/fs/test.rs"
  - "apps/web/tauri/src-tauri/Cargo.toml"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission.rs"
  - "apps/web/tauri/src-tauri/src/macos_notification_permission/test.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(desktop): honor notification preferences and stabilize bundle updates

[#7532](https://github.com/macro-inc/macro/pull/7532), merged 2026-10-07.

## Symptom

Desktop notifications could disregard local preferences or macOS permission state. Desktop bundle downloads and rollbacks also had state handling problems.

## Root cause

Notification dispatch needed to recheck the preference after the asynchronous permission lookup.

## Fix

`PlatformNotificationProvider.tsx` supplies a current preference check, and `tauri/notification.ts` consults it immediately before dispatch. The desktop change also updates permission handling and the bundle updater's download and rollback paths.

## How it was found

_not recorded_

## Prevention

`apps/web/tauri/src-tauri/src/macos_notification_permission/test.rs` covers native permission state. The bundle updater updates `asset_service/test.rs` and the `network_test.rs`, `persistence_test.rs`, and `rollback_test.rs` service tests.

## Prior art

None found.
