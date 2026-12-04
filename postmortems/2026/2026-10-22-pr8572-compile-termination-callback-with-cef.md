---
pr: 8572
title: "fix(desktop): compile termination callback with CEF"
date: 2026-10-22
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/observability/native-lifecycle.ts"
  - "apps/web/tauri/desktop-cef/AGENTS.md"
  - "apps/web/tauri/src-tauri/README.md"
  - "apps/web/tauri/src-tauri/src/desktop/macrod.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
severity: user-facing
source: backfilled
---

# fix(desktop): compile termination callback with CEF

[#8572](https://github.com/macro-inc/macro/pull/8572), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The [v2026.10.22.0 macOS DMG build](https://github.com/macro-inc/macro/actions/runs/39843016274/job/120048885927) fails with Rust E0593: the CEF Tauri fork expects two arguments for `on_web_content_process_terminate`, while the regular fork expects one.

## Fix

- Register the CEF callback with its termination-details argument while keeping the existing recovery logic shared with iOS and WKWebView builds.
- Correct the native diagnostics documentation for Chromium macOS termination reporting.
- Remove an existing trailing blank line that fails the Tauri workspace formatting check.
- Bump Android `versionCode` to 17 as required for changes to the shared native tree. Apply `skip-ios-update` and `skip-android-update` because the mobile native/web contract is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
