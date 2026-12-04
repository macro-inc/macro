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
source: backfilled
---

# fix(desktop): restore macOS notification delivery

[#7978](https://github.com/macro-inc/macro/pull/7978), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Use UserNotifications for macOS permission and delivery to prevent silently dropped desktop alerts, with native and adapter regression tests and verified local notification delivery.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/tauri/notification.test.ts`

## Prior art

_not recorded_
