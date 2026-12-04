---
pr: 3714
title: "fix(tauri): bundle updater fixes"
date: 2026-06-02
area: "tauri"
crates: []
paths:
  - "infra/stacks/authentication-service/index.ts"
  - "js/app/.gitignore"
  - "js/app/justfile"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/package.json"
  - "js/app/packages/app/scripts/write-bundle-manifest.mjs"
  - "js/app/packages/core/mobile/NativeAppUpdateRequiredDialog.tsx"
  - "js/app/packages/tauri/src/TauriProvider.tsx"
  - "js/app/scripts/smoke-bundle-updater-server.ts"
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/macro_bundle_updater_plugin/Cargo.toml"
  - "js/app/tauri/macro_bundle_updater_plugin/src/domain/models.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/domain/ports.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/outbound/api_client.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/outbound/system_info.rs"
  - "js/app/tauri/src-tauri/Cargo.toml"
  - "js/app/tauri/src-tauri/build.rs"
  - "js/app/tauri/src-tauri/src/lib.rs"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/authentication_service/src/main.rs"
  - "rust/cloud-storage/native_app_service/Cargo.toml"
  - "rust/cloud-storage/native_app_service/src/domain/models.rs"
  - "rust/cloud-storage/native_app_service/src/domain/ports.rs"
  - "rust/cloud-storage/native_app_service/src/domain/service.rs"
  - "rust/cloud-storage/native_app_service/src/inbound.rs"
  - "rust/cloud-storage/native_app_service/src/outbound.rs"
  - "rust/cloud-storage/native_app_service/src/tests.rs"
  - "rust/cloud-storage/tools/native_app_server/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(tauri): bundle updater fixes

[#3714](https://github.com/macro-inc/macro/pull/3714), merged 2026-06-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

There were a few failure modes for our tauri bundle updater:

1. It would pull older bundles than what was currently installed on user's device.
2. It would use out-of-date cached bundles when user updated the app in TestFlight / App Store.
3. It would pull bundles that included breaking changes for your version of the app.

These issues are all fixed with these changes. On `bun run build` we generate a `dist/bundle-manifest.json` that includes epoch millisecond `bundleBuild` version number. We can use this to determine whether an update is out-of-date. Additionally, we can add bundle update policies to retroactively revoke breaking bundles that have already been downloaded.

Also included is a script for generating a server for doing end-to-end smoke tests of the auto-updater.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/native_app_service/src/tests.rs`

## Prior art

_not recorded_
