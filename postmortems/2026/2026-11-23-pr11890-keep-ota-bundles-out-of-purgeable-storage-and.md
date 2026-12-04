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
source: backfilled
---

# fix(android): keep OTA bundles out of purgeable storage and check their files

[#11890](https://github.com/macro-inc/macro/pull/11890), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

The Android app kept its over-the-air web bundles in its cache directory.
Android, and some vendors' storage cleaners, delete cache files when storage
runs low, and the deletion can take some of a bundle's files while leaving the
rest. Startup only checked that the saved bundle still had its `index.html`,
manifest and completion record. So a bundle that had lost its startup chunks
was still served: the document loaded, its scripts got 404s, and the app
showed a blank screen without sending any telemetry. That repeated on every
launch until the user cleared the app's storage. Losing a lazy chunk instead
produced repeated `failed_load_recovery` reloads. iOS had the same storage
problem and moved its bundles in #10154; Android was left on the cache path.

## Fix

- **Storage:** Android bundles and their markers now live in
  `<app data>/bundle-updates`, the same layout iOS uses. The old cache
  contents are ignored, as on iOS: the first launch of this release uses the
  embedded bundle and downloads the current one again. Android app data is
  already excluded from backups by the manifest's backup rules.
- **File list:** each extraction now writes every extracted file and its size
  (except the downloaded archive) into the `<n>.complete` record.
- **File check:** before startup serves a saved or completed bundle, and
  before an update reuses a cached download, the updater checks that every
  listed file is still there at that size. If one is missing, it falls back to
  the embedded bundle with the new `files_missing` rejection and downloads the
  bundle again.
- **Older records:** records written by earlier releases contain only the
  bundle build. They are still accepted, with nothing to check, so desktop and
  iOS bundles that are already installed are not downloaded again.
- **Telemetry:** startup reports how long the saved-bundle check took as
  `native_bundle_startup_check_ms` on `native_webview_started`. The check
  reads the metadata of about a thousand files on the startup path, so this
  shows its real cost on phones.
- **Release:** the Android `versionCode` goes to 29 with `--no-min`. Older
  installs keep receiving web bundles; they get the fix when Play updates
  them.

Notes for review:
- **Check order:** startup now checks the build and native floor before the
  completion record. A bundle that fails both checks now reports
  `older_than_embedded` where it used to report `extraction_incomplete`.
- **Native downgrade:** an older native build reads the new record format as
  an incomplete extraction. After a downgrade, that build therefore uses its
  embedded bundle and downloads once.
- **iOS and desktop:** they get the same file check. Their storage location
  does not change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/observability/native-lifecycle.test.ts`
- `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/files_test.rs`
- `apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/interruption_test.rs`

## Prior art

_not recorded_
