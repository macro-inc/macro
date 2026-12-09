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
source: enriched
---

# fix(ios): keep OTA bundles out of purgeable storage

[#10154](https://github.com/macro-inc/macro/pull/10154), merged 2026-11-09.

## Symptom

The iOS app could lose its active OTA bundle or updater markers under storage pressure.

## Root cause

The native updater stored both in `Library/Caches`, which iOS can purge.

## Fix

The bundle updater's `outbound/system_info.rs` and `inbound/plugin.rs` use one storage-path helper for downloads and markers. On iOS, the path is a backup-excluded Application Support directory, and older cache contents are ignored.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
