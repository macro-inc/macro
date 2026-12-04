---
pr: 3656
title: "fix(mobile): auto-update ux"
date: 2026-05-29
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/tauri/src/TauriProvider.tsx"
  - "js/app/tauri/Cargo.lock"
  - "js/app/tauri/macro_bundle_updater_plugin/Cargo.toml"
  - "js/app/tauri/macro_bundle_updater_plugin/src/domain/models.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/domain/ports.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "js/app/tauri/macro_bundle_updater_plugin/src/outbound/system_info.rs"
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(mobile): auto-update ux

[#3656](https://github.com/macro-inc/macro/pull/3656), merged 2026-05-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Bundle downloads on app start, if connected to wifi (moved this check to tauri side).

On app background, there is a brief window in which we can still execute javascript. If we have a new bundle, we attempt to apply it when app is backgrounded.

As a fallback, we apply it when app is opened again.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
