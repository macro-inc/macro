---
pr: 9273
title: "fix(auth): keep native sign-in alive through app update reloads"
date: 2026-11-04
area: "auth"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/min-native-build.json"
  - "apps/web/native-commands.json"
  - "apps/web/src/lib/core/auth/native-auth.test.ts"
  - "apps/web/src/lib/core/auth/native-auth.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.test.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.ts"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/reload_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/gen/apple/NotificationServiceExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/ShareExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
severity: user-facing
source: enriched
---

# fix(auth): keep native sign-in alive through app update reloads

[#9273](https://github.com/macro-inc/macro/pull/9273), merged 2026-11-04.

## Symptom

A native sign-in could succeed in the auth sheet and still return the user to Login.

## Root cause

Applying a ready OTA bundle when the page hid could destroy the JavaScript waiting for the sheet result.

## Fix

`native-auth.ts` holds automatic reloads while the sheet is active. The hold also reaches the native bundle updater so its foreground handling respects the same operation.

## How it was found

Production telemetry linked login-route reloads to app updates.

## Prevention

`apps/web/src/lib/core/auth/native-auth.test.ts`, `apps/web/src/lib/core/util/reloadForNewerBuild.test.ts`, and `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/reload_test.rs` cover the reload hold.

## Prior art

None found.
