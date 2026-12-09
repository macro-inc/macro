---
pr: 12133
title: "fix(mobile): stop iOS OTA restart loops and bound native cache memory"
date: 2026-12-04
area: "mobile"
crates:
  - "macro_bundle_updater_plugin"
  - "graphql_cache_plugin"
  - "src-tauri"
  - "cache-core"
  - "cache-turso"
  - "web"
paths:
  - "apps/web/native-commands.json"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/tauri/graphql_cache_plugin/AGENTS.md"
  - "apps/web/tauri/graphql_cache_plugin/src/commands.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/commands/test.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/authority.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/recovery.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/engine/test.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/lib.rs"
  - "apps/web/tauri/graphql_cache_plugin/src/sync/test/transport.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/models.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/persistence_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/rollback_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/domain/service/staged_download_test.rs"
  - "apps/web/tauri/macro_bundle_updater_plugin/src/outbound/system_info.rs"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/diagnostics/ios.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/src/web_content_recovery.rs"
  - "crates/local_cache/cache_core/src/engine.rs"
  - "crates/local_cache/cache_core/src/engine/test.rs"
  - "crates/local_cache/cache_core/src/record_selection/cache.rs"
  - "crates/local_cache/cache_turso/src/driver.rs"
  - "crates/local_cache/cache_turso/src/storage.rs"
  - "crates/local_cache/cache_turso/src/storage/test/startup.rs"
severity: user-facing
source: written
---

# fix(mobile): stop iOS OTA restart loops and bound native cache memory

[#12133](https://github.com/macro-inc/macro/pull/12133), merged 2026-12-04.

## Symptom

Mobile users on iOS experienced repeated app restarts: double-restarts right after App Store or TestFlight updates (`entrypoint_unreadable` / `NotFound`), repeated background WebContent process reloads after suspension, transient `perform_update` failures when iOS backup exclusion errored, and memory pressure in the native host process.

## Root cause

Three native issues compounded on iOS:

1. `BundleRoot::persist` and `persist_pending_bundle` wrote absolute paths into `bundle_root` and `pending_bundle_root`; iOS relocates the app container UUID on store updates, making saved paths unreadable (`NotFound`). `bundle_storage_dir()` also returned errors from `exclude_from_backup(&path)?` fatally on every updater call.
2. `on_web_content_process_terminate` in `src-tauri/src/lib.rs` unconditionally called `webview.reload()` even when the mobile app was suspended, restarting terminated webviews in the background.
3. The native GraphQL cache kept desktop budgets (`10,000` hot records and `8,000` Turso pages) on mobile, freed nothing on `UIApplicationDidReceiveMemoryWarningNotification`, and never unregistered `OpInterner` / dependency bindings for reloaded or terminated documents.

## Fix

1. Persist OTA bundle markers relative to `bundle-updates` (rejecting `..` traversal), automatically relocate legacy absolute paths across container moves across startup, pending-download reuse, and unoffered-pending cleanup, and log instead of failing on iOS `exclude_from_backup` errors.
2. Add `WebContentRecovery` to defer mobile `on_web_content_process_terminate` reloads while suspended until `WindowEvent::Resumed` (skipping the racing `run_event_resumed` OTA reload on that same resume) or `WindowEvent::Focused(true)` (recovering cleanly after temporary iOS interruptions that return via `sceneDidBecomeActive:` without `Resumed`).
3. Cap mobile native defaults to `2,500` hot records and `2,000` Turso pages, add `Engine::shrink_memory` and `TursoStorage::shrink_memory` invoked off the UI thread on iOS memory warnings, add `graphql_cache_teardown_client` for `pagehide`/`dispose`, synchronously snapshot and drop terminated webviews' ops before reloading, and ignore late registrations from retired client IDs.

## How it was found

PostHog mobile lifecycle telemetry and Datadog RUM/OTel span & log analysis (showing 186 iOS `entrypoint_unreadable` `NotFound` rejections during an App Store rollout, 54–107 daily iOS WebContent terminations with up to 25 kills per PID, and `exclude_from_backup` failures), paired with source inspection of the Tauri plugins and cache crates.

## Prevention

Added regression tests covering iOS container-relocation persistence and path traversal (`macro_bundle_updater_plugin/src/domain/service/persistence_test.rs`), background WebContent reload deferral (`src-tauri/src/web_content_recovery.rs`), cache memory eviction (`crates/local_cache/cache_core/src/engine/test.rs`, `crates/local_cache/cache_turso/src/storage/test/startup.rs`), race-free webview/client teardown and retired-client guards (`graphql_cache_plugin/src/engine/test.rs`, `graphql_cache_plugin/src/commands/test.rs`), and pre-init disposal ordering (`apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`).

## Prior art

- `postmortems/2026/2026-11-25-pr12082-end-a-desktop-update-in-one-restart.md`: staged-download pending marker handling across startup and update checks.
- `postmortems/2026/2026-11-17-pr11075-skip-bundle-updates-built-from-the-running-commit.md`: bundle updater startup selection and update check metadata.
