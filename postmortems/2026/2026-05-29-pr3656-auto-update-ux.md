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
source: enriched
---

# fix(mobile): auto-update ux

[#3656](https://github.com/macro-inc/macro/pull/3656), merged 2026-05-29.

## Symptom

_not recorded_

## Root cause

Mobile bundle updates checked Wi-Fi in `TauriProvider.tsx` and applied the ready bundle through the frontend flow.

## Fix

Move Wi-Fi gating to the Tauri update service and start the download on app startup when allowed. Attempt to apply the downloaded bundle when the app backgrounds, with a retry on return. Send manual download approval from `Account.tsx` through `grant_bundle_update`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
