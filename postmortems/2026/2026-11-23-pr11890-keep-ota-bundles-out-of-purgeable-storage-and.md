---
pr: 11890
title: "fix(android): keep OTA bundles out of purgeable storage and check their files"
date: 2026-11-23
area: "android"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/src/observability/generated/bundle-updater.ts"
  - "apps/web/src/observability/native-lifecycle.test.ts"
  - "apps/web/src/observability/native-lifecycle.ts"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/completion.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/completion/test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/ports.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/files_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/interruption_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/startup.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/fs.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/fs/test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/system_info.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "docs/development/android.md"
severity: user-facing
source: enriched
---

# fix(android): keep OTA bundles out of purgeable storage and check their files

[#11890](https://github.com/macro-inc/macro/pull/11890), merged 2026-11-23.

## Symptom

Android could repeatedly start to a blank screen after cache cleanup removed part of a saved web bundle.

## Root cause

The updater stored Android bundles in purgeable storage and checked only the manifest, index, and completion marker before serving one.

## Fix

Move Android bundles and markers to app data storage. Record extracted file sizes and verify bundle contents before selecting a saved bundle, with startup telemetry for verification.

## How it was found

_not recorded_

## Prevention

Added bundle verification coverage in the updater's `domain/completion/test.rs` and `outbound/fs/test.rs`, plus native lifecycle coverage.

## Prior art

- [#10154](https://github.com/macro-inc/macro/pull/10154): Moved iOS OTA bundles out of purgeable storage.
