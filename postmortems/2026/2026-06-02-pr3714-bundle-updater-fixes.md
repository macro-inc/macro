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
source: enriched
---

# fix(tauri): bundle updater fixes

[#3714](https://github.com/macro-inc/macro/pull/3714), merged 2026-06-02.

## Symptom

The native updater could install an older or incompatible web bundle, or reuse stale cached assets after a native app update.

## Root cause

The updater lacked a monotonic bundle build identifier and compatibility policies for selecting and retaining cached bundles.

## Fix

`write-bundle-manifest.mjs` writes a manifest with a time-based `bundleBuild` identifier. The updater uses bundle versions and server-provided policies to select compatible updates and revoke downloaded bundles.

## How it was found

_not recorded_

## Prevention

The bundle-selection tests in `rust/cloud-storage/native_app_service/src/tests.rs` changed alongside the update policy.

## Prior art

- [#3656](https://github.com/macro-inc/macro/pull/3656): previously changed the native bundle update flow and status UI.
