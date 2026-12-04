---
pr: 10154
title: "fix(ios): keep OTA bundles out of purgeable storage"
date: 2026-11-09
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/tauri/Cargo.lock"
  - "apps/web/tauri/desktop-cef/Cargo.lock"
  - "apps/web/tauri/macro_bundle_updater_plugin/Cargo.toml"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/ports.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/inbound/plugin.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/fs.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/system_info.rs"
  - "apps/web/tauri/src-tauri/README.md"
severity: user-facing
source: backfilled
---

# fix(ios): keep OTA bundles out of purgeable storage

[#10154](https://github.com/macro-inc/macro/pull/10154), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

iOS can purge `Library/Caches` under storage pressure. The updater stores the
active OTA bundle and its persistence markers there, so a purge can remove the
assets the app expects to load.

## Fix

- Store iOS downloads and markers in
  `Application Support/<bundle-identifier>/bundle-updates`, excluded from
  backup because bundles can be downloaded again.
- Route startup, downloads, apply, clear, and acknowledgement through one
  storage-path helper; other platforms keep their existing cache location.
- Ignore legacy cache contents instead of migrating them. The first launch
  uses embedded assets and checks for a fresh download.
- Document the storage and rollout behavior in the native guides.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
