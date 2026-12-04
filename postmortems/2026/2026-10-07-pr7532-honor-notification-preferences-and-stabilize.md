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
source: backfilled
---

# fix(desktop): honor notification preferences and stabilize bundle updates

[#7532](https://github.com/macro-inc/macro/pull/7532), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Honor desktop notification preferences and macOS permissions, and fix desktop bundle download gating and rollback persistence.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/network_test.rs`
- `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/persistence_test.rs`
- `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/rollback_test.rs`

## Prior art

_not recorded_
